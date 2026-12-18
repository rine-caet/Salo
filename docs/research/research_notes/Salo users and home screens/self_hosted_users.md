# Self-hosted / privacy-first health, nutrition, fitness and habit tracker users

Research depth note: ~14 tool calls. Search snippets were thin on forum/issue-tracker detail; several questions have real gaps (flagged). Labels: facts carry a source and year; inferences are separate.

## 1. Who self-hosts these apps, and why (surveys)

### Takeaway
The self-hosting population is young-to-middle-aged, overwhelmingly technical, and treats it as a hobby first, privacy second. Health/fitness apps are a niche slice of it, so the "one admin, many family users" pattern is the norm, not the exception.

### Cited Findings
- selfh.st 2025 Self-Host User Survey (not an official r/selfhosted survey, though that community is a major source of respondents): 4,081 completed responses (about 3,700 in 2024) — [selfh.st 2025 results](https://selfh.st/survey/2025-results/)
- Reasons for self-hosting (multi-select, n=4,081, 2025): Hobby 94.6%, Privacy 86.3%, Cost 63.6%, Convenience 63.3%, Education 60.6%, Flexibility 58.2%, Business 12.9% — [selfh.st raw JSON](https://raw.githubusercontent.com/selfhst/cdn/main/assets/surveys/annual/2025-results.json)
- Age (n=4,051, 2025): 12-19 3.1%, 20-29 29.9%, 30-39 37.8%, 40-49 20.8%, 50-59 7.1%, 60-69 1.3% — same JSON
- Career field (n=4,005, 2025): Technology 80.6%, non-technology 19.4% — same JSON
- Linux and Docker dominate (more than four in five on Linux per a write-up) — [Linuxiac on 2025 results](https://linuxiac.com/self-hosters-confirm-it-again-linux-dominates-the-homelab-os-space/)
- Mealie's own October 2024 survey: most respondents had used it under a year, ~25% for 1-2 years — [Mealie survey overview](https://docs.mealie.io/news/surveys/2024-october/overview/)
- Mealie survey free-text (Q13) most requested items: OIDC/login improvements, offline/PWA support, Grocy and Bring integration, better import, ingredient merging, calendar export, simpler UI — [Mealie Q13](https://mealie.io/news/surveys/2024-october/q13/)
- Mealie survey family quotes: spouse "loves this and enjoys importing recipes from the web when she has time"; "brought harmony to our household"; "improved my marriage" by ending arguments over meals/shopping; one user "slowly getting my family to use it" — [Mealie Q13](https://mealie.io/news/surveys/2024-october/q13/)
- Home Assistant community project Metron (food diary and weight tracker for the whole household, v0.5.1): author overweight most of his life, found commercial apps "riddled with ads" keeping data on their servers; per-person diary/goals/weight, shared saved foods and meals; "No account, no cloud, no ads"; MyFitnessPal import and CSV export; barcode via Open Food Facts — [HA community: Metron](https://community.home-assistant.io/t/metron-a-private-food-diary-and-weight-tracker-for-the-whole-household/1034177)
- Home Assistant community also has per-person hydration tracking with its own Lovelace card, a drink-reminder blueprint, and Fitbit water data pulled into dashboards — [Personal Hydration Manager](https://community.home-assistant.io/t/personal-hydration-manager-track-water-intake-per-person/1019358); [drink reminder via helpers](https://community.home-assistant.io/t/drink-water-reminder-tracker-via-helpers/554751)
- Endurain (self-hosted Strava-like) markets itself as no tracking, no ads, AGPL-3.0, Docker; its Strava integration needs an internet-reachable API endpoint (project/listing claims, not audited) — [Endurain README](https://raw.githubusercontent.com/endurain-project/endurain/master/README.md); [AlternativeTo](https://alternativeto.net/software/endurain/about)
- Loop Habit Tracker: works offline, no account, data never sent anywhere; tracks positive habits only (per FAQ via review) — [Loop site](https://loophabits.org); [Freedom251 review](https://freedom251.com/apps/loop-habit-tracker/)

### Inferences
- Roughly two thirds of self-hosters are 20-39 and four fifths work in tech, so a "friend who hosts for his household" is a typical admin; the people he hosts for are the atypical ones (non-tech, older).
- Privacy is a near-universal stated motive but is secondary to hobby interest; a tracker must be pleasant, not only private.

### Gaps
- No health/fitness-specific demographic or gender breakdown found. The survey page text lacked charts; only the raw JSON was usable, and I did not read any other question in it.
- Beaver Habit Tracker, FitTrackee, Grocy and Fitnotes-style user data not found.

## 2. Why people leave mainstream trackers

### Takeaway
Concrete triggers are a mega-breach (MyFitnessPal 2018), paywalling formerly free core features (MyFitnessPal barcode 2022), and forced account consolidation into an ad company (Fitbit to Google). Evidence of mass migration to self-hosted tools specifically is thin.

### Cited Findings
- MyFitnessPal breach (2018): Under Armour disclosed ~150 million accounts accessed, found 25 March 2018 after a February intrusion; usernames, emails and hashed passwords taken, no payment data; among the largest breaches by account count — [NBC News](https://www.nbcnews.com/tech/security/under-armour-says-data-hacked-150m-myfitnesspal-app-accounts-n861406); [MacRumors](https://www.macrumors.com/2018/03/29/myfitnesspal-data-breach/)
- MyFitnessPal barcode scanner moved to Premium (announced Aug 2022; existing free users kept it until 1 Oct 2022, new accounts from 1 Sep needed a subscription; Premium reported ~$19.99/month); strong backlash and "alternatives with free scanners" coverage — [MFP blog](https://blog.myfitnesspal.com/barcode-scan-moving-to-myfitnesspal-premium/); [Droid Life](https://www.droid-life.com/2022/08/24/myfitnesspal-puts-barcode-scanner-behind-premium-paywall/); [Slashdot/Verge](https://news.slashdot.org/story/22/08/25/1955238/myfitnesspal-paywalls-barcode-scanner-that-made-counting-calories-easy)
- Fitbit to Google: Google announced in 2022 that accounts must move to Google accounts; deadline later moved to 2 Feb 2026; per Google help, Fitbit-account access ends 19 May 2026 and data deletion processing begins 15 July 2026 for those who do not migrate. Users on Fitbit's forum objected to profile data (height, weight) moving to the Google account; Google says Fitbit data stays separate from ad data; some users report Strava sync broke after migration — [Google support](https://support.google.com/fitbit/answer/14237024); [The Register 2022](https://www.theregister.com/2022/09/23/fitbit_accounts_to_be_replaced/); [Fitbit community thread](https://community.fitbit.com/t5/Android-App/My-thoughts-about-the-Fitbit-app-and-Google-migration/m-p/5780176/highlight/true)
- Strava/Garmin API conflict: Strava sued Garmin Sept 2025 then dropped it about three weeks later and agreed to Garmin's attribution rules; Strava had restricted its own API in Nov 2024 (incl. AI training) — [Cycling Weekly](https://www.cyclingweekly.com/news/strava-walks-away-from-garmin-legal-action-users-of-both-can-relax); [DC Rainmaker 2025](https://www.dcrainmaker.com/2025/10/strava-rolls-out-garmin-attribution-prior-to-deadline.html). Sources differ on how settled the patent side is.
- Mozilla Privacy Not Included (2022): 18 of 25 reproductive-health apps/devices got the warning label; wearables (Garmin, Fitbit, Apple Watch, Oura, Whoop) did not; 29 of 32 mental-health/prayer apps got it (2022), 19 of 32 in 2023 follow-up — [Mozilla Foundation](https://www.mozillafoundation.org/en/blog/in-post-roe-v-wade-era-mozilla-labels-18-of-25-popular-period-and-pregnancy-tracking-tech-with-privacy-not-included-warning/). Not a general fitness/nutrition study.

### Inferences
- Salo's strongest honest pitch: no account harvesting, no ads, no paywalled basics (barcode/food lookup), and easy export/import (Metron and others lead with MyFitnessPal import and CSV export).
- Trust events cited are about accounts and basics, which suggests "no sign-up wall for guests, free forever, your data in a file you can take" matters more than abstract privacy language.

### Gaps
- No verified data on how many users actually moved from MFP/Fitbit/Strava to self-hosted tools. Mozilla's "80% of fitness apps sell your privacy" headline was seen only as a link title and not verified, so not used. No Lose It! specific incident found.

## 3. One admin, many family members

### Takeaway
Evidence is mostly anecdotal: family adoption is hard when it adds logins or is merely "technical"; it works when the app solves a shared pain (meals, shopping) and the admin keeps it reliable.

### Cited Findings
- Blog post by a self-hoster: built a home server expecting family use but is the only one interested; wife "mainly wants things that work, with minimal logins"; kids prefer their own apps; family "only notice when something stops working" — [Noted via fossfeed](https://fossfeed.com/noted/lonely-reality-of-self-hosting)
- Hacker News comment (2022): a smart 64-year-old relative will not learn git/docker to install self-hostable tools; setup must be easier — [HN](https://hn.svelte.dev/item/30781536)
- r/selfhosted mirror: worry that Paperless-ngx has too steep a learning curve for non-technical users; Lemmy commenters recommend apps that look like familiar consumer apps for family — [r/selfhosted mirror](https://t.me/s/r_selfhosted/50299) (low-quality mirror)
- Mealie docs for households: admin creates an account per member under Settings > Users — [ElfHosted Mealie docs](https://docs.elfhosted.com/app/mealie/)
- Grocy: multi-user with per-user settings; no native app, uses PWA or community apps that need server URL plus API key; scanning cited as the time-saver — [selfhosted.sh Grocy](https://selfhosted-sh.pages.dev/grocy-household-management). Mealie is web-only on mobile per one comparison (same source set, see [ElfHosted](https://docs.elfhosted.com/app/mealie/)).
- The admin carries updates, backups and security (same Grocy source).

### Inferences
- Pain points to design against, mostly inferred from the above and not directly measured for trackers: typing a server address, creating/receiving an account, understanding what the app is for, and no habit to return daily.
- Per-person data inside a shared household (Metron's model: own diary and goals, shared foods) fits the family case; the admin should be able to create accounts or invite links and a family member should never see server jargon.

### Gaps
- No direct research on non-technical household members of self-hosted health trackers (sign-up, server address confusion, motivation). Reddit threads about spouses were not retrievable via this search tool. Nothing on a friend-hosts-for-household scenario.

## 4. Most requested features

### Takeaway
Across Mealie's survey, the HA community and project pages, the repeat themes are: offline/PWA mobile use, SSO/login simplicity, import/export, barcode/food database, per-person tracking, calendar/planning and simple dashboards. Hydration appears as a commonly built add-on.

### Cited Findings
- Mealie survey requests: offline/PWA support, OIDC/login, calendar export, integrations, UI simplification — [Mealie Q13](https://mealie.io/news/surveys/2024-october/q13/)
- HA community builds: per-person water tracker with card, reminder blueprint, Fitbit water on dashboard, weight via smart scale — links in section 1
- wger: open request for lifting programs that do not fit its routine model (#848, snapshot from 2021); request to read data from other fitness services; openScale added wger weight sync; Flutter app request for APK via Obtainium — [wger issues](https://www.github.com/wger-project/wger/issues); [openScale #683](https://github.com/oliexdev/openScale/issues/683); [wger Flutter issues](https://www.github.com/wger-project/flutter/issues)
- Water tracking is a recurring request on mainstream apps (Trainerize, Cronometer, WHOOP, Bevel): unit choice, targets, reminders, widget — [Trainerize ideas](https://ideas.abcfitness.com/forums/940789-client-gym-members-abc-trainerize/suggestions/48839582-water-intake-tracking); [Cronometer](https://forums.cronometer.com/discussion/comment/20575)
- Loop Habit Tracker users: offline, no account; one limitation is no negative/quit habits — see section 1.

### Inferences
- Quick-add water buttons with per-person goals, calendar-based habit view, offline-tolerant PWA, and one-click data export are table-stakes asks.

### Gaps
- No ranked request list from wger, FitTrackee, Endurain, Beaver Habit Tracker or Loop issue trackers; the search tool could not sort by reactions. Recommend checking those trackers directly.

## Implications for Salo (kept separate from facts)
- Welcome page: hide server jargon; for family, an invite link or admin-created account with the name pre-filled; one sentence on what Salo is (food, water, workouts, habit quests, weight, journal, hero) and "your data stays in your household"; show that nothing is paywalled. First-run choice (theme) is low-friction; avoid more than a few steps.
- Home/today screen: one glanceable page per person with the few daily things (water quick-add, today's meals, today's quests with calendar entry, weight nudge, hero state); the reward loop is needed because the main documented failure is household members who stop caring unless it pays off.
- Admin vs. family: admin-only surfaces (server, backup, export, user creation) kept out of the family's default view; clear "who am I logged in as" for shared devices.
- Friend-hosted household: the welcome page must work with no knowledge of the owner's server, and the app should keep working offline/PWA-style where possible.
