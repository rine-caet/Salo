//! Anonymous webpage nutrition metadata extractor (`schema.org` JSON-LD `Recipe` / `NutritionInformation`).

use std::error::Error as _;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect::Policy;
use reqwest::{Client, Url};
use salo_core::NutrientsPer100;
use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};

const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;

/// Nutrition preview extracted from a public recipe or food webpage.
#[derive(Debug, Clone, Serialize)]
pub struct ImportedNutritionPreview {
    pub name: String,
    pub brand: Option<String>,
    pub serving_label: String,
    pub serving_grams: f64,
    pub nutrients_per_100: NutrientsPer100,
    pub per_serving: NutrientsPer100,
    pub source_url: String,
}

const MAX_REDIRECTS: usize = 5;
const PRIVATE_URL: &str = "local or private network URLs are not allowed";

/// Whether an address is anything but the public internet: loopback, private, link-local,
/// shared (100.64/10, Tailscale), multicast, reserved or documentation ranges, and IPv6 forms
/// that carry such an IPv4 address (mapped, compatible, NAT64, 6to4).
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_v4(v4),
        IpAddr::V6(v6) => {
            let seg = v6.segments();
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_forbidden_v4(v4);
            }
            // ::/96: unspecified, loopback and the deprecated IPv4-compatible form; never public.
            if seg[..6] == [0, 0, 0, 0, 0, 0] {
                return true;
            }
            // NAT64 (64:ff9b::/96) reaches the IPv4 address in its last 32 bits.
            if seg[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                let v4 = Ipv4Addr::new(
                    (seg[6] >> 8) as u8,
                    seg[6] as u8,
                    (seg[7] >> 8) as u8,
                    seg[7] as u8,
                );
                return is_forbidden_v4(v4);
            }
            // 6to4 (2002::/16) embeds an IPv4 address in segments 1-2.
            if seg[0] == 0x2002 {
                let v4 = Ipv4Addr::new(
                    (seg[1] >> 8) as u8,
                    seg[1] as u8,
                    (seg[2] >> 8) as u8,
                    seg[2] as u8,
                );
                if is_forbidden_v4(v4) {
                    return true;
                }
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
                || (seg[0] & 0xffc0) == 0xfec0 // site-local (deprecated)
                || (seg[0] == 0x2001 && seg[1] == 0x0db8) // documentation
                || (seg[0] == 0x2001 && seg[1] == 0) // Teredo
                || (seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2] == 1) // local-use NAT64
                || seg[0] == 0x0100 && seg[1..4] == [0, 0, 0] // discard-only
        }
    }
}

fn is_forbidden_v4(v4: Ipv4Addr) -> bool {
    let [a, b, c, _] = v4.octets();
    a == 0 // "this network"
        || v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
        || a >= 240 // reserved
        || (a == 100 && (64..128).contains(&b)) // shared address space, Tailscale
        || (a == 192 && b == 0 && c == 0) // IETF protocol assignments
        || (a == 198 && (b == 18 || b == 19)) // benchmarking
}

/// Validates that a user-supplied URL is a public `http://` or `https://` address (SSRF guard).
///
/// This checks only what the URL itself says. Names are checked again once resolved, on every
/// connection including redirects, by the client from [`public_client`].
pub fn validate_public_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("URL is required".to_string()));
    }

    let url =
        Url::parse(trimmed).map_err(|_| AppError::BadRequest("invalid URL format".to_string()))?;
    check_public_url(&url)?;
    Ok(url)
}

fn check_public_url(url: &Url) -> AppResult<()> {
    match url.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(AppError::BadRequest(
                "only http:// and https:// URLs are allowed".to_string(),
            ))
        }
    }

    let host = url
        .host_str()
        .ok_or_else(|| AppError::BadRequest("URL must include a hostname".to_string()))?;
    // The URL parser has already turned any IPv4 spelling (`0x7f.1`, `2130706433`) into
    // dotted form and put IPv6 in brackets.
    let forbidden = match host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        Ok(ip) => is_forbidden_ip(ip),
        Err(_) => is_local_name(host),
    };
    if forbidden {
        return Err(AppError::BadRequest(PRIVATE_URL.to_string()));
    }
    Ok(())
}

/// Names that only mean something on this machine or network (with or without a trailing dot).
fn is_local_name(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    if name.is_empty() || name.parse::<IpAddr>().is_ok() {
        return true;
    }
    name == "localhost"
        || [".localhost", ".local", ".internal", ".lan", ".home.arpa"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

/// Resolves names like the system does, then refuses the lot if any address is not public, so a
/// name pointing into the LAN (or rebinding to it) is never connected to.
#[derive(Debug, Default)]
pub struct PublicOnlyResolver;

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            if is_local_name(&host) {
                return Err(PRIVATE_URL.into());
            }
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if addrs.is_empty() {
                return Err(format!("{host} did not resolve").into());
            }
            check_resolved(&addrs)?;
            let addrs: Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

/// Refuses a name if any one of its addresses is not public.
fn check_resolved(addrs: &[SocketAddr]) -> Result<(), &'static str> {
    if addrs.iter().any(|a| is_forbidden_ip(a.ip())) {
        Err(PRIVATE_URL)
    } else {
        Ok(())
    }
}

/// Whether a redirect may be followed: a few hops at most, each to a public URL.
pub fn redirect_allowed(next: &Url, hops_so_far: usize) -> bool {
    hops_so_far < MAX_REDIRECTS && check_public_url(next).is_ok()
}

/// HTTP client for addresses a user typed: no proxy, every resolved address and every redirect
/// checked.
pub fn public_client(timeout: Duration, user_agent: &str) -> reqwest::Result<Client> {
    Client::builder()
        .timeout(timeout)
        .user_agent(user_agent)
        .no_proxy()
        .dns_resolver(Arc::new(PublicOnlyResolver))
        .redirect(Policy::custom(|attempt| {
            if redirect_allowed(attempt.url(), attempt.previous().len()) {
                attempt.follow()
            } else {
                attempt.error(PRIVATE_URL)
            }
        }))
        .build()
}

/// Reads at most `max` bytes of a body, then stops (the rest is never downloaded).
pub async fn read_capped(mut resp: reqwest::Response, max: usize) -> reqwest::Result<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        let room = max - out.len();
        if chunk.len() >= room {
            out.extend_from_slice(&chunk[..room]);
            break;
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// An error with its causes, so "blocked" reasons from the resolver or redirect policy show.
pub fn error_chain(e: &reqwest::Error) -> String {
    let mut msg = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        msg.push_str(": ");
        msg.push_str(&s.to_string());
        source = s.source();
    }
    msg
}

/// Fetches a public webpage anonymously and extracts structured nutrition metadata if present.
/// `client` must come from [`public_client`].
pub async fn fetch_and_extract(
    client: &Client,
    raw_url: &str,
) -> AppResult<ImportedNutritionPreview> {
    let url = validate_public_url(raw_url)?;
    let resp = client
        .get(url.clone())
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|e| {
            let chain = error_chain(&e);
            if chain.contains(PRIVATE_URL) {
                AppError::BadRequest(PRIVATE_URL.to_string())
            } else {
                AppError::BadRequest(format!("could not fetch webpage: {chain}"))
            }
        })?;

    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "webpage returned HTTP {}",
            resp.status()
        )));
    }

    let bytes = read_capped(resp, MAX_HTML_BYTES)
        .await
        .map_err(|e| AppError::BadRequest(format!("failed reading webpage: {e}")))?;
    let html = String::from_utf8_lossy(&bytes);

    extract_nutrition_from_html(&html, url.as_str()).ok_or_else(|| {
        AppError::NotFound(
            "no structured nutrition metadata found on that webpage — try copying and pasting the nutrition text instead"
                .to_string(),
        )
    })
}

/// Extracts `schema.org` `Recipe` / `NutritionInformation` JSON-LD from raw HTML.
pub fn extract_nutrition_from_html(
    html: &str,
    source_url: &str,
) -> Option<ImportedNutritionPreview> {
    let blocks = extract_json_ld_blocks(html);
    for block in blocks {
        let Ok(parsed) = serde_json::from_str::<Value>(&block) else {
            continue;
        };
        if let Some(found) = find_nutrition_in_value(&parsed, source_url, None) {
            return Some(found);
        }
    }
    None
}

fn extract_json_ld_blocks(html: &str) -> Vec<String> {
    let lower = html.to_lowercase();
    let mut blocks = Vec::new();
    let mut search_from = 0;

    while let Some(rel_start) = lower[search_from..].find("<script") {
        let tag_start = search_from + rel_start;
        let Some(rel_gt) = lower[tag_start..].find('>') else {
            break;
        };
        let open_end = tag_start + rel_gt + 1;
        let tag_attrs = &lower[tag_start..open_end];

        let Some(rel_close) = lower[open_end..].find("</script>") else {
            break;
        };
        let close_start = open_end + rel_close;

        if tag_attrs.contains("application/ld+json") {
            blocks.push(html[open_end..close_start].trim().to_string());
        }
        search_from = close_start + "</script>".len();
    }

    blocks
}

fn find_nutrition_in_value(
    val: &Value,
    source_url: &str,
    fallback_name: Option<&str>,
) -> Option<ImportedNutritionPreview> {
    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(found) = find_nutrition_in_value(item, source_url, fallback_name) {
                    return Some(found);
                }
            }
            None
        }
        Value::Object(map) => {
            let obj_name = map
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(fallback_name);

            if is_type(map.get("@type"), "Recipe") {
                if let Some(nut_val) = map.get("nutrition") {
                    if let Some(preview) = build_preview_from_nutrition(
                        nut_val,
                        obj_name.unwrap_or("Imported Recipe"),
                        map.get("author").and_then(extract_author_name),
                        source_url,
                    ) {
                        return Some(preview);
                    }
                }
            }

            if is_type(map.get("@type"), "NutritionInformation") {
                if let Some(preview) = build_preview_from_nutrition(
                    val,
                    obj_name.unwrap_or("Imported Food"),
                    None,
                    source_url,
                ) {
                    return Some(preview);
                }
            }

            if let Some(graph) = map.get("@graph") {
                if let Some(found) = find_nutrition_in_value(graph, source_url, obj_name) {
                    return Some(found);
                }
            }

            for (k, v) in map {
                if k == "@graph" {
                    continue;
                }
                if v.is_object() || v.is_array() {
                    if let Some(found) = find_nutrition_in_value(v, source_url, obj_name) {
                        return Some(found);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn build_preview_from_nutrition(
    nut: &Value,
    name: &str,
    author: Option<String>,
    source_url: &str,
) -> Option<ImportedNutritionPreview> {
    let obj = nut.as_object()?;
    let kcal = parse_nutrient_number(obj.get("calories")).unwrap_or(0.0);
    let protein_g = parse_nutrient_number(obj.get("proteinContent")).unwrap_or(0.0);
    let carbs_g = parse_nutrient_number(obj.get("carbohydrateContent")).unwrap_or(0.0);
    let fat_g = parse_nutrient_number(obj.get("fatContent")).unwrap_or(0.0);

    if kcal <= 0.0 && protein_g <= 0.0 && carbs_g <= 0.0 && fat_g <= 0.0 {
        return None;
    }

    let fiber_g = parse_nutrient_number(obj.get("fiberContent")).unwrap_or(0.0);
    let sugar_g = parse_nutrient_number(obj.get("sugarContent")).unwrap_or(0.0);
    let sodium_mg = parse_sodium_mg(obj.get("sodiumContent")).unwrap_or(0.0);

    let serving_label = obj
        .get("servingSize")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1 serving")
        .to_string();

    let serving_grams = parse_serving_grams(&serving_label).unwrap_or(100.0);
    let factor = 100.0 / serving_grams;

    let per_serving = NutrientsPer100 {
        kcal,
        protein_g,
        carbs_g,
        fat_g,
        fiber_g,
        sugar_g,
        sodium_mg,
    };

    let nutrients_per_100 = NutrientsPer100 {
        kcal: round_1(kcal * factor),
        protein_g: round_1(protein_g * factor),
        carbs_g: round_1(carbs_g * factor),
        fat_g: round_1(fat_g * factor),
        fiber_g: round_1(fiber_g * factor),
        sugar_g: round_1(sugar_g * factor),
        sodium_mg: round_1(sodium_mg * factor),
    };

    let brand = author.or_else(|| {
        Url::parse(source_url)
            .ok()
            .and_then(|u| u.host_str().map(ToString::to_string))
    });

    Some(ImportedNutritionPreview {
        name: name.to_string(),
        brand,
        serving_label,
        serving_grams,
        nutrients_per_100,
        per_serving,
        source_url: source_url.to_string(),
    })
}

fn is_type(ty: Option<&Value>, target: &str) -> bool {
    match ty {
        Some(Value::String(s)) => {
            s.eq_ignore_ascii_case(target) || s.ends_with(&format!("/{target}"))
        }
        Some(Value::Array(arr)) => arr.iter().any(|v| is_type(Some(v), target)),
        _ => false,
    }
}

fn extract_author_name(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Object(m) => m
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        Value::Array(arr) => arr.iter().find_map(extract_author_name),
        _ => None,
    }
}

fn parse_nutrient_number(val: Option<&Value>) -> Option<f64> {
    let v = val?;
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite() && *x >= 0.0),
        Value::String(s) => extract_first_number(s).filter(|x| *x >= 0.0),
        _ => None,
    }
}

fn parse_sodium_mg(val: Option<&Value>) -> Option<f64> {
    let v = val?;
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite() && *x >= 0.0),
        Value::String(s) => {
            let num = extract_first_number(s).filter(|x| *x >= 0.0)?;
            let low = s.to_lowercase();
            if low.contains("mg") {
                Some(num)
            } else if low.contains('g') {
                Some(num * 1_000.0)
            } else {
                Some(num)
            }
        }
        _ => None,
    }
}

fn parse_serving_grams(label: &str) -> Option<f64> {
    let lower = label.to_lowercase();
    let bytes = lower.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'g' || (b == b'm' && bytes.get(idx + 1) == Some(&b'l')) {
            // Walk backwards skipping optional spaces to grab the preceding number
            let mut end = idx;
            while end > 0 && bytes[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            let mut start = end;
            while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
                start -= 1;
            }
            if start < end {
                if let Ok(n) = lower[start..end].parse::<f64>() {
                    if n > 0.0 && n.is_finite() {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

fn extract_first_number(s: &str) -> Option<f64> {
    let mut started = false;
    let mut buf = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || (ch == '.' && started && !buf.contains('.')) {
            started = true;
            buf.push(ch);
        } else if started {
            break;
        }
    }
    buf.parse::<f64>().ok().filter(|n| n.is_finite())
}

#[inline]
fn round_1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_wordpress_graph_recipe_nutrition() {
        let html = r#"
        <html><head>
        <script type="application/ld+json">
        {
          "@context": "https://schema.org",
          "@graph": [
            { "@type": "WebSite", "name": "Example Cooking" },
            {
              "@type": "Recipe",
              "name": "Chicken Adobo",
              "author": { "@type": "Person", "name": "Home Kitchen" },
              "nutrition": {
                "@type": "NutritionInformation",
                "calories": "370 kcal",
                "proteinContent": "33 g",
                "carbohydrateContent": "8.4 g",
                "fatContent": "22.4 g",
                "fiberContent": "0.4 g",
                "sugarContent": "3.6 g",
                "sodiumContent": "1080 mg",
                "servingSize": "1 serving (200g)"
              }
            }
          ]
        }
        </script>
        </head><body></body></html>
        "#;

        let res = extract_nutrition_from_html(html, "https://example.com/adobo").unwrap();
        assert_eq!(res.name, "Chicken Adobo");
        assert_eq!(res.brand.as_deref(), Some("Home Kitchen"));
        assert_eq!(res.serving_grams, 200.0);
        assert_eq!(res.per_serving.kcal, 370.0);
        assert_eq!(res.nutrients_per_100.kcal, 185.0);
        assert_eq!(res.nutrients_per_100.protein_g, 16.5);
        assert_eq!(res.nutrients_per_100.sodium_mg, 540.0);
    }

    #[test]
    fn rejects_disguised_private_addresses() {
        for url in [
            "http://localhost./",
            "http://LOCALHOST:8080/",
            "http://app.localhost./",
            "http://[::ffff:127.0.0.1]/",
            "http://[::ffff:7f00:1]:8080/",
            "http://[::ffff:192.168.1.1]/",
            "http://[::127.0.0.1]/",
            "http://[::1]/",
            "http://[64:ff9b::a00:1]/",
            "http://[2002:c0a8:101::1]/",
            "http://[fd7a:115c:a1e0::1]/",
            "http://[fe80::1]/",
            "http://[ff02::1]/",
            "http://100.64.0.1/",
            "http://100.127.255.254/",
            "http://0.0.0.0/",
            "http://0.1.2.3/",
            "http://169.254.169.254/",
            "http://224.0.0.1/",
            "http://255.255.255.255/",
            "http://2130706433/",
            "http://0x7f.1/",
            "http://nas.lan/",
            "http://router.home.arpa/",
            "http://printer.local./",
        ] {
            assert!(validate_public_url(url).is_err(), "{url} allowed");
        }
        for url in [
            "http://100.128.0.1/",
            "http://8.8.8.8/",
            "https://[2606:4700:4700::1111]/",
            "https://example.com./recipe",
        ] {
            assert!(validate_public_url(url).is_ok(), "{url} refused");
        }
    }

    #[test]
    fn a_name_with_any_private_address_is_refused() {
        let public: SocketAddr = "93.184.216.34:0".parse().unwrap();
        let private: SocketAddr = "[::ffff:10.0.0.5]:0".parse().unwrap();
        assert!(check_resolved(&[public]).is_ok());
        assert!(check_resolved(&[public, private]).is_err());
        assert!(check_resolved(&["100.100.100.100:0".parse().unwrap()]).is_err());
    }

    #[tokio::test]
    async fn resolver_refuses_names_that_reach_this_machine() {
        for name in ["localhost", "localhost."] {
            let res = PublicOnlyResolver.resolve(name.parse().unwrap()).await;
            assert!(res.is_err(), "{name} resolved");
        }
    }

    #[test]
    fn redirects_are_checked_and_limited() {
        let public = Url::parse("https://example.com/a").unwrap();
        assert!(redirect_allowed(&public, 0));
        assert!(!redirect_allowed(&public, MAX_REDIRECTS));
        for private in [
            "http://127.0.0.1/",
            "http://localhost./x",
            "http://[::ffff:10.0.0.1]/",
        ] {
            assert!(
                !redirect_allowed(&Url::parse(private).unwrap(), 0),
                "{private}"
            );
        }
        assert!(!redirect_allowed(
            &Url::parse("file:///etc/passwd").unwrap(),
            0
        ));
    }

    /// A server that promises 10 MB and then stalls: only the cap is read, and the read ends.
    #[tokio::test]
    async fn body_is_capped_without_reading_the_rest() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 2048];
            let _ = sock.read(&mut buf).await;
            sock.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 10485760\r\n\r\n")
                .await
                .unwrap();
            let chunk = vec![b'a'; 64 * 1024];
            for _ in 0..8 {
                sock.write_all(&chunk).await.unwrap();
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        });
        let resp = Client::new()
            .get(format!("http://{addr}/"))
            .send()
            .await
            .unwrap();
        let body = tokio::time::timeout(Duration::from_secs(10), read_capped(resp, 100_000))
            .await
            .expect("read_capped must stop at the cap")
            .unwrap();
        assert_eq!(body.len(), 100_000);
    }

    #[test]
    fn rejects_private_and_loopback_urls() {
        assert!(validate_public_url("http://127.0.0.1:8080").is_err());
        assert!(validate_public_url("http://localhost/admin").is_err());
        assert!(validate_public_url("http://192.168.1.42:8080").is_err());
        assert!(validate_public_url("file:///etc/passwd").is_err());
        assert!(validate_public_url("https://www.justonecookbook.com/gyudon/").is_ok());
    }
}
