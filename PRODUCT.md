# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

(One Svelte web app, served by the Salo server and wrapped as the Android app and the desktop app.)

## Users

Two groups, equally important (owner, 2026-12-18):

- **Households on a shared server.** One person hosts Salo (the owner, or a friend running his own server) and invites family or housemates with invite codes. Many invited members are not technical: they did not set the server up and have not read any guide.
- **Self-hosters.** People who find Salo, install it on their own PC or small board computer, and often use it alone or with a partner.

Both use it daily, mostly from an Android phone, sometimes from a desktop.

## Product Purpose

Salo is a privacy-first, self-hosted companion for food, training and small daily habits, in one calm, warm app people want to open every day. Success: people understand what Salo can do without being taught, log their day in a few taps, and keep coming back.

## Positioning

- Everything lives on the household's own server: no accounts with a company, no ads, no third-party loading.
- One app instead of several: food and calories, water (planned), workout routines, habit/daily/to-do quests with a calendar, weight, journal, and a small hero who levels up, with a weekly boss and an evening recap.
- A cozy cottage feel ("a warm desk lamp, not enterprise software") rather than a clinical tracker.

## Operating Context

- The server runs at home (user service, dedicated service or portable folder) and is reached on the home network or through Tailscale; the `salo` command manages it.
- Phone and desktop sync offline-first, so both show the same data.
- New people arrive via an invite from the host; the first account on a new server becomes the admin.
- A nutrition-only mode hides Plan and the hero for people who only want food tracking.

## Capabilities and Constraints

- Tabs today: Train, Food, Plan, Profile (Settings inside Profile), with Weight and Journal reached from the (+) sheet and other tabs. Planned: a Home tab, a floating round (+), water tracking, a welcome page before sign-in.
- Nine colour themes; the window light follows the time of day.
- Works offline on Android; nothing loads from third-party servers (fonts are bundled).
- Database changes go in new migrations only; shipped migrations are never edited.
- Undecided: what Home shows; who the welcome page speaks to beyond invited household members.

## Brand Commitments

- Name: Salo.
- Cozy cottage identity (Stardew-like warmth); calm and gentle in tone.

## Evidence on Hand

- Owner's observation (2026-12-18): family members, the friend, and other people shown the app all failed to understand what Salo can do. They missed how to log things with (+), workout plans, the hero/boss/recap, and quests with the calendar.
- User and market research (2026-12-18): `docs/research/reports/Salo users and home screens.md`, notes in `docs/research/research_notes/`. Key points: admins are technical hobbyists; invited members are not technical; upfront tours test no better than none; empty states and user-started help teach best; Today screens that bury the main task were badly received (MyFitnessPal, Google Health 2026).
- No testimonials, usage metrics or store reviews exist; do not invent any.

## Product Principles

1. Private by default: the household's data stays on its own server.
2. Show what Salo can do where people already are; never rely on a manual or a guide.
3. Built for the invited member, not only the person who set it up.
4. One calm place for the whole day: food, training and habits together.
5. Warm and low-pressure: the app should feel like a cozy room, never a chore list.

## Accessibility & Inclusion

- Text contrast at least 4.5:1 in every theme and light phase; touch targets at least 44px.
- Motion respects reduced-motion settings.
