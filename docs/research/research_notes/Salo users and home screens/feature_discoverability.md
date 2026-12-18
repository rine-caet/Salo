# Feature discoverability, onboarding and first-run understanding in multi-feature apps

Method note: ~13 search/fetch calls. NN/g empty-states and mobile-onboarding pages were fetched directly. Everything else is from search summaries (not fetched in full) and is flagged where weak. Vendor benchmark figures are from vendors' own B2B SaaS customer bases, not consumer or household apps.

## 1. Why users fail to discover features in apps with many tabs/sections

### Takeaway
Hidden or low-salience navigation roughly halves discoverability, and what sits on the first screen signals what matters. Vendor data show most features in a product get little use. There is no solid academic or consumer-app study on "all-in-one" apps specifically.

### Cited Findings
- NN/g study (Dec 2015, 179 participants, 6 sites): hiding main navigation behind a menu cut discoverability almost in half and raised task time and perceived difficulty. Combo (visible plus hidden) navigation did best on mobile. Larger, high-contrast, clearly labeled ("Browse") menus did better. Fix: visible or combo nav, larger footprint, sticky, clear label. Note: 2015 data, on websites. A secondary source gives a different figure (about 20% drop), so check the primary before quoting a number. — [NN/g Hamburger menus](https://www.nngroup.com/articles/hamburger-menus/), [NN/g video summary](https://www.nngroup.com/videos/hamburger-menus/)
- NN/g (progressive disclosure, 2006 article): placing an item on the initial screen signals that it matters; the key design risk is getting the primary/secondary split right. Prioritized features help people understand a system better. — [NN/g Progressive disclosure](https://nngroup.com/articles/progressive-disclosure/)
- Pendo 2019 Feature Adoption Report (615 subscriptions, Pendo customers' B2B software): 80% of features are rarely or never used. Later Pendo benchmark: median feature adoption 6.4%, with about 6.4% of features driving 80% of clicks. A Pendo blog gives 12% for 80% of clicks, so the figures are inconsistent across Pendo's own material. These are vendor-tagged data, 2019 and later. — [Pendo 2019 report](https://www.pendo.io/resources/the-2019-feature-adoption-report/), [Mind the Product](https://www.mindtheproduct.com/users-engage-with-6-of-product-features-product-benchmark-findings.md)
- NN/g (Kaplan, 2021): complex apps not yet configured by the user are full of empty states in early use, so a user's first look at many sections is a blank one. — [NN/g Empty states](https://www.nngroup.com/articles/empty-state-interface-design/)

### Inferences
- A multi-tab app that shows only tab labels asks users to infer the contents of each section from a word and an icon. Labels plus a visible summary of each area's content should reduce guesswork.
- Low feature adoption is the norm even in well-run products, so some features going unseen is expected. Priorities matter more than showing everything.

### Gaps
- No peer-reviewed study found on discoverability in consumer all-in-one or wellness/tracker apps.
- No primary NN/g or Baymard source found on bottom-tab-bar discoverability in 2020 or later. Baymard research is mostly e-commerce, so little applies.

## 2. Onboarding tours/carousels vs contextual hints, progressive disclosure, empty states, value on first screen

### Takeaway
Independent evidence is skeptical of upfront tutorials (NN/g, Apple). Contextual, user-initiated, short guidance and useful empty states are the recommended alternatives. Vendor completion numbers show low engagement with tours, but completion does not equal understanding.

### Cited Findings
- NN/g quant test (70 users, 4 apps, deck-of-cards tutorials): tutorial readers were slightly less successful (91% vs 94%), rated tasks harder (4.92 vs 5.49 on a 1-7 ease scale), and were not faster (93.5s vs 85.2s). NN/g advises avoiding onboarding where possible and improving the interface instead. The article date is not confirmed (the study is probably 2020 or earlier). — [NN/g Mobile tutorials](https://www.nngroup.com/articles/mobile-tutorials/), [video](https://www.nngroup.com/videos/onboarding-skip-it-when-possible/)
- NN/g, Kendrick, 21 June 2020: onboarding is justified when the app needs user info to start, depends on user context, or has unique or unfamiliar features. Avoid promoting features at first launch (except truly new or advanced ones); use contextual help to highlight features when they become useful; example: a habit tracker could highlight statistics after 7 days of data. Error messages can also teach. Test without onboarding first. — [NN/g Mobile-app onboarding](https://www.nngroup.com/articles/mobile-app-onboarding/)
- NN/g, 2021: empty states should (1) show system status, (2) give learning cues, which are more effective and better remembered than forced tutorials because they are applied immediately ("pull revelations"), and (3) give direct pathways with buttons or links to key tasks (e.g. Loggly offers "add sources" or "load demo data"). The article cites no studies; it rests on design reasoning and examples. — [NN/g Empty states](https://www.nngroup.com/articles/empty-state-interface-design/)
- Apple HIG (Onboarding): make it fast, fun and optional; users want to start immediately; weave brief onboarding into the main experience; place instructions near the relevant UI; onboarding comes after launch. Points to TipKit. Official page: developer.apple.com/design/human-interface-guidelines/onboarding. — [Apple HIG (via search)](https://developer.apple.com/design/human-interface-guidelines/onboarding.md)
- Material (older M1/M2 pages): three models (Self-Select, Quickstart, Top User Benefits, the last a carousel of at most three benefits); avoid forced up-front education; nudge the first key action; teach gestures only when needed and show once; if users seem unclear late in the first session, offer a prompt to learn how to use the app. Older material, not M3. — [Material onboarding](https://m1.material.io/growth-communications/onboarding.html), [Material feature discovery](https://m1.material.io:443/growth-communications/feature-discovery.html)
- Tour completion benchmarks (vendor data, B2B SaaS, definitions differ): Chameleon (15M interactions) overall 61% (older 2019 report); Chameleon 2024: 33.5% average, five-step tours 21.6%; UserGuiding median 19.5%; Produktly 464 products median 29%; Appcues 2025 checklists average 3.7 steps with 62% completion; Userpilot checklists 19.2%. Chameleon: user-launched ("self-serve") tours complete far more often (123% higher, baseline unstated), checklist-launched tours 21% more, progress indicators +12%. Appcues warns completion does not mean onboarding success. — [Chameleon](https://www.chameleon.io/blog/product-tour-benchmarks-highlights), [Appcues benchmarks](https://www.appcues.com/blog/product-adoption-benchmarks), [Produktly](https://produktly.com/research/saas-onboarding-benchmarks-2026), [UserGuiding](https://userguiding.com/blog/onboarding-statistics/)
- Coach marks case: one small case study (Livefront, 8 participants) found original coach marks were skipped by almost every user; an optional guided setup with a scrim got 6/8 to read and use them. Single case, not rigorous. — [Livefront](https://medium.com/livefront/put-me-in-coach-marks-8146c61ca875)

### Inferences
- The two authorities (NN/g, Apple) and the vendors converge on short, optional, in-context teaching; none provide retention lift numbers I could verify. No credible figure linking tours or carousels to retention was found.
- For a self-hosted hobby app with no analytics, "user-initiated" help (a visible "What can Salo do?" entry) fits the evidence better than an auto-launched tour.
- Empty states are the best place to teach: each section's first-visit state can say what it is for, show a sample, and offer one button.

### Gaps
- No retention/activation lifts tied to specific onboarding techniques that I could verify from primary data. Many "onboarding improves retention x%" claims are marketing blogs and were excluded.
- Exact date of NN/g tutorial study not confirmed. Apple/Google text read only via search summary.
- No evidence on "show value on the first screen" beyond Material's "nudge first key action" and NN/g empty-state advice.

## 3. Home/dashboard as a map of the app; risks

### Takeaway
No rigorous research found on home screens as app maps. Practitioner and vendor guidance favors a few outcome-focused summaries, and warns that dashboards built from available data rather than decisions go unused.

### Cited Findings
- NN/g progressive disclosure: first-screen placement conveys importance, so the home screen necessarily tells users what the app is "about." — [NN/g](https://nngroup.com/articles/progressive-disclosure/)
- NN/g empty-state guidance: summary tiles should still carry a direct pathway ("add your first entry") when empty. — [NN/g](https://www.nngroup.com/articles/empty-state-interface-design/)
- Vendor mobile dashboard guidance (ArcGIS, Infor Birst): keep mobile dashboards minimal, put KPIs at top, stack vertically, limit interaction, make touch targets easy. These are tool docs, not research. — [ArcGIS](https://doc.arcgis.com/en/dashboards/11.1/reference/dashboards-on-your-smartphone.htm), [Birst](https://docs.infor.com/birst/2025.x/en-us/birstolh/mobile_user/nsc1655271156432.html)
- Dashboards unused: claims such as "60-80% of dashboards go unused" circulate but I could not trace them to a published measurement (flag as unreliable). Databox argues dashboards fail when built for available data, not for a decision; metric overload is a cause. Gartner abstract says marketers are overwhelmed by crowded dashboards. A 2018 IEEE VIS paper (secondary summary) says "dashboard" covers several jobs, including monitoring and motivation. — [Databox](https://databox.com/dashboard-graveyard), [Gartner abstract](https://www.gartner.com/en/documents/5252363), [insightsoftware](https://www.insightsoftware.com/simba/blog/the-usability-of-dashboards-part-1-does-anyone-actually-use-these-things/)

### Inferences
- A home tab can act as the map if each tile is both a summary (today's water, next quest) and a shortcut into its area, with an empty-state action when there is no data. Keep tile count low.
- Risk: a gamified hero plus many tiles can bury the map. Ranking by what a new user can do today (not all data) follows the "decision, not data" point.

### Gaps
- No NN/g or academic study found on mobile home screens as navigation hubs, nor on tile/summary-as-shortcut affordance. Dashboard-nobody-reads evidence is anecdotal.

## 4. Teaching features to less technical users (e.g. invited family)

### Takeaway
Evidence is thin and mostly practitioner. Role-based, short invitee flows and help that shows exact steps appear most useful. Older-adult research favors step-by-step help and helper support.

### Cited Findings
- Practitioner guidance (Userpilot, Appcues): most apps onboard only the admin and neglect invited users; give invitees a shorter flow focused on their tasks and their own "getting started" checklist. — [Appcues invited users](https://appcues.com/blog/user-onboarding-strategies-invited-users), [Userpilot](https://userpilot.com/blog/?p=3120)
- Household apps use roles (owner/member/guest) and invite states (accepted/pending/expired); the 1Password community thread shows invitees creating accounts but seeing no shared content, so confirm the invite lands on actual content. Vendor docs and a forum thread only. — [Home Manager](https://www.mintlify.com/Alexander-Malpica/home-manager-app/features/household-management), [1Password community](https://1password.community/discussion/comment/536703)
- HCI on older adults: UBC work (Leung 2012, older) found older adults mainly want exact steps for a task and prefer manuals over trial and error. Synapse (2022, 18 adults 60+) let a helper record interactive guidance with trial-and-error support. An NSF-listed study (date unconfirmed, 14 interviews plus 36-person experiment) examined help seeking from family. — [Leung 2012](https://www.cs.ubc.ca/labs/edapt/papers/leung2012.pdf), [Synapse](https://ar5iv.labs.arxiv.org/html/2209.09596), [NSF record](https://par.nsf.gov/biblio/10134436)

### Inferences
- A family member invited by the owner likely arrives without the owner's motivation. A short "what this app is for, and what you can do here" page tied to the owner's setup, plus a welcome that shows what the owner already tracks, fits the practitioner advice.
- Concrete, step-labelled actions ("Tap + to log a glass") fit the older-adult findings better than abstract feature descriptions.

### Gaps
- No peer-reviewed study on onboarding invited household members to a shared tracker/habit app. Older-adult studies are not the same population as general non-technical family members.

## Summary: what works vs what does not (evidence-weighted)
- Does not work or weak: deck-of-cards tutorials (NN/g test), auto-launched long tours (completion about 20-35% in vendor data), hidden navigation (NN/g 2015), feature promotion at first launch (NN/g 2020), blank empty states.
- Better supported: visible/labeled navigation, empty states with explanation plus action and optional sample data, contextual tips when a feature becomes relevant (e.g. after 7 days of data), user-initiated help, short checklists with progress, role-aware invitee flow. Support is mostly guidance and vendor data; few controlled studies exist.
