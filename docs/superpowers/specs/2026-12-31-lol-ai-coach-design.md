# LoL AI Coach — Design Document

**Date:** 2026-12-31
**Status:** Approved (2026-12-31)
**Target Users:** Personal use (owner + 1 friend, easily shareable as a Windows `.exe` with up to ~5 Flex/Clash friends)

---

## 1. Intent & Why

Build a lightweight, ad-free, personal desktop companion inspired by **iTero** (`itero.gg`) for *League of Legends*. Unlike generic stat overlays that show static tier lists, this app combines:

- **Pro match data** (Oracle's Elixir & Leaguepedia) and **recent high-Elo public match data** (Riot `Match-V5` snapshot per patch),
- **Personal skill & mastery** (mastery, recent games, winrate, comfort) and **premade friend pools** (for Duo/Flex/Clash),
- **Dynamic builds & runes** matched to the enemy composition with 1-click import into the League client,
- **Post-game phase-by-phase coaching** parsed from `Match-V5` + `Timeline`,
- **Hybrid AI**: deterministic statistical scoring (exact numbers, zero hallucination) paired with a Spanish natural-language coaching layer via **Gemini API** (BYOK).

## 2. Goals, Non-Goals & Anti-Goals

### Goals
1. **Automatic Champion Select detection** via the local League Client (**LCU API**): bans, ally/enemy picks, assigned role, queue mode, and visible premade friends.
2. **Context-aware draft recommendations** balancing counter-picks, ally synergy/comp balance, pro + recent high-Elo meta, and personal champion skill (mastery + winrate + recency).
3. **Premade / Flex / Clash support:** When friends from a saved roster are in the party, cross-reference their champion pools and suggest flex picks, swaps, and team synergies.
4. **Dynamic builds, runes & summoner spells** tailored to the matchup and enemy damage/threat profile, with **1-click rune import** into the LoL client.
5. **Automatic post-game analysis** breaking down Early/Laning (0–14m), Mid (14–25m), Late (25m+), Objectives, Vision, Deaths (classified by context), and Itemization against role/Elo benchmarks.
6. **Hybrid AI explanations (Spanish):** Gemini API explains *why* a pick/build is recommended and turns deterministic post-game metrics into concrete, actionable coaching.
7. **\$0/month infrastructure:** Automated GitHub Actions snapshot pipeline on a **public** GitHub repo + lightweight Windows desktop app (`Tauri v2`) + direct BYOK API keys (Riot Personal Key + Gemini API Key).

### Non-Goals (v1)
- Public multi-tenant SaaS, user auth, billing, or web app hosting.
- Reading League of Legends game memory or rendering in-game DirectX overlays.
- Real-time / mid-game tactical coaching, enemy cooldown timers, or summoner spell tracking.
- Training deep neural networks from scratch on millions of matches (v1 uses transparent weighted scoring with empirical Bayes smoothing; ML models can replace scoring weights later if needed).

### Anti-Goals
- **Riot ToS / anti-cheat risk:** Zero game memory access, zero de-anonymization of random SoloQ allies, zero live mid-game decision hints.
- **Hallucinated stats:** The LLM must never invent winrates, counters, items, or timestamps absent from the deterministic engine's JSON output.
- **Overwolf-level bloat:** Must stay lightweight in RAM and disk (native Tauri v2 footprint, no bundled Python runtime on user PCs).
- **Hardcoded secrets:** Riot API and Gemini API keys must never be baked into shared `.exe` binaries or committed to git.

## 3. Constraints & Riot Policy Boundaries

- **Riot Developer API Limits:** Personal Key = **20 req/s**, **100 req/2 min** (no 24h expiration, unlike Dev Keys). Completed `Match-V5` matches are immutable and must be cached permanently in local SQLite.
- **Pro Match Data Gap:** Riot `Match-V5` does not expose official tournament-realm pro matches. Pro data must come from free public sources: **Oracle's Elixir** (CSV datasets of major/regional leagues) and **Leaguepedia Cargo API** (drafts, bans, results).
- **LCU API:** Local HTTPS on `127.0.0.1:<port>` with self-signed certificate and Basic auth (`riot:<token>`) read from the League Client lockfile. Used for reading gameflow, champ select, lobby party members, and local mastery, plus writing one dedicated rune page.
- **Ranked Anonymity:** In Ranked Solo/Duo, random allies are anonymized by Riot (`Ally 1..5`) and must remain anonymized. Only **premade party members** (matched by Riot ID against the user's saved Friends Roster) are resolved for Flex/Duo/Clash synergy advice.
- **Public GitHub repo:** Only aggregated public data, compiled snapshots, and installer releases live in GitHub. Zero API keys or personal match histories are ever pushed to the repo.
- **Data Freshness vs. Cost:** Friends' PCs must **not** independently scrape thousands of high-Elo matches from Riot API. A shared scheduled GitHub Actions workflow incrementally accumulates a compressed patch snapshot (`snapshot.db.zst`) downloaded by every desktop client.
- **Match-V5 Call Cost:** Every match with timeline costs **2 API calls** (`match` + `timeline`). Daily pipeline runs stay comfortably within Personal Key limits by sampling bounded batches per patch and accumulating incrementally across runs.

## 4. Approaches Considered

| Approach | Summary | Trade-offs | Decision |
|---|---|---|---|
| **A. 100% Local** | Each `.exe` fetches pro CSVs + Riot API directly with no shared pipeline. | \$0 cost and simple setup, but duplicates Riot API load, shares no meta cache across friends, and makes API key distribution fragile. | Rejected |
| **B. Tauri v2 Desktop + Public GitHub Actions Snapshot (Direct BYOK)** | Lightweight Rust+React desktop app, local SQLite cache, daily Python pipeline in a **public** GitHub Actions workflow publishing a compressed `snapshot.db`, direct BYOK Riot Personal Key + Gemini Key per user. | \$0/month, unlimited Actions minutes, no GitHub token needed for friends, fast/tiny `.exe` (~10–15 MB), zero proxy/server to maintain. Slight initial setup for GitHub Actions & each friend generating their own free Riot Personal Key. | **Selected** |
| **C. Desktop + Full Cloud Backend (FastAPI + Postgres)** | Always-on server handling ingestion, shared friend history, auth, and LLM calls. | Over-engineered for 2–5 users; introduces hosting costs and ongoing maintenance. | Rejected |

## 5. Architecture & Technical Design

### 5.1 Repository Layout
```text
lol-coach/
├── apps/desktop/              # Tauri v2 desktop app (Windows first)
│   ├── src/                   # React + TypeScript + Vite frontend
│   └── src-tauri/             # Rust backend: LCU, SQLite, snapshot sync, scoring, post-game parser, Gemini client, keyring
├── pipeline/                  # Python ETL scripts (runs ONLY in GitHub Actions, never bundled into .exe)
│   ├── config.yaml            # Regions (KR, EUW1, LA1), Elo buckets for benchmarks, pro league scope
│   ├── ingest_ddragon.py      # Patch versions, champions, items, runes, summoners (es_MX/es_ES + en_US)
│   ├── ingest_pro.py          # Leaguepedia Cargo API (unattended daily) + optional Oracle's Elixir CSV enrichment
│   ├── ingest_matches.py      # Bounded incremental Riot Match-V5 sampling (KR/EUW1/LA1 Master+ + LA1 Elo benchmarks)
│   ├── build_snapshot.py      # Aggregates stats, matchups, synergies, builds, benchmarks -> snapshot.db.zst + manifest.json
│   └── requirements.txt
├── .github/workflows/
│   └── update-snapshot.yml    # Daily scheduled snapshot build & publish to public GitHub Releases
└── docs/superpowers/specs/
```

**Key call:** Keeping Python strictly inside GitHub Actions and running the desktop app in **Tauri v2 (Rust + React/TS)** keeps the `.exe` small (~10–15 MB) with minimal RAM and no Python installation required for friends.

### 5.2 Pipeline Sampling Scope & Pro Alignment
- **Global Meta, Matchups, Synergies & Builds:** `KR` + `EUW1` **Master / Grandmaster / Challenger** via Riot `Match-V5` (incremental rolling accumulation per patch across daily runs, persisted via GitHub Actions cache so sample sizes grow every day without blowing rate limits).
- **Local Regional Meta & Elo-Matched Benchmarks:** `LA1` (**LAN**) **Master+** plus **Elo-matched sampling** (configurable tier list in `pipeline/config.yaml`, starting with the user's & friends' current rank brackets so post-game benchmarks truly compare against same-Elo peers rather than only Master+).
- **Full Platform-to-Routing Mapping:** Supports `LA1`/`LA2`/`NA1`/`BR1` → `americas`, `EUW1`/`EUN1` → `europe`, `KR`/`JP1` → `asia` (default onboarding region: `LA1`).
- **Pro Data Strategy:**
  - **Primary unattended daily source:** **Leaguepedia Cargo API** (Tier 1 + major regional leagues: LCK, LPL, LEC, LTA/LCS; rolling last 30 days / 2–3 patches).
  - **Optional manual enrichment:** **Oracle's Elixir CSV** loader script (takes a seeded CSV URL/file since Oracle's Elixir publishes via Google Drive rather than a stable REST API).
  - Pro matches run 1–2 patches behind live, so pro rows store their exact `patch` and are time-decayed and clearly tagged `Pro`.

### 5.3 Database Separation (Two SQLite Files)
1. **`snapshot.db` (read-only reference, atomically swapped on update):**
   - `meta` (patch, built_at, sha256, sources summary, sample sizes, covered_regions, covered_elo_tiers)
   - `champions`, `items`, `runes`, `summoner_spells` (localized Spanish names + IDs + tags/damage profile)
   - `champion_role_stats` (patch, region_group, role, elo_tier, games, wins, pickrate, banrate, source: `soloq` | `pro`)
   - `matchup_stats` (patch, champ_id, role, enemy_champ_id, enemy_role, games, wins, avg_gd10, avg_csd10, source)
   - `synergy_stats` (patch, champ_a, role_a, champ_b, role_b, games, wins, source)
   - `recommended_builds` (patch, champ_id, role, enemy_champ_id nullable, region_group, rune_pages JSON, spells JSON, core_items JSON, situational_items JSON, games, wins)
   - `role_benchmarks` (champ_id nullable, role, region_group, elo_tier, metric percentiles: CS@10, CS/m, GD@10/14, vision/m, KP%, deaths_pre10, obj_participation, dmg_share)
2. **`user.db` (local read/write per PC):**
   - `settings` (region, platform_route, scoring weights, gemini_model, active Riot ID, snapshot repo URL, proxy URL)
   - `friends_roster` (riot_id, puuid, preferred_roles, cached champion pool/mastery JSON, last_synced)
   - `summoner_profiles` (puuid, tier/rank, last_synced)
   - `champion_mastery_cache` (puuid, champ_id, mastery_level, mastery_points, last_play_time)
   - `matches` (match_id PK, queue_id, patch, game_creation, duration, summary JSON, immutable flag)
   - `match_timelines` (match_id PK, compressed compact extracted events/frames JSON)
   - `post_game_reports` (match_id PK, puuid, deterministic_metrics JSON, llm_coaching_md nullable, created_at)
   - `draft_history` (id, timestamp, queue_id, mode, draft_state JSON, recommendations JSON, picked_champ_id)

### 5.4 Core Subsystems

#### A. Snapshot Sync (Startup & Background)
- Desktop checks `manifest.json` from the **public** GitHub Releases URL (no GitHub token required).
- If `snapshot_version` is newer than local, downloads `snapshot.db.zst`, verifies SHA-256, decompresses to a temp file, and atomically swaps `snapshot.db`.
- If offline or download fails, continues using the cached snapshot and shows a patch-freshness badge.

#### B. Personal Account Sync & LCU Live Connector (Rust)
- **Resumable History Sync:** On onboarding (and per roster friend), syncs the **last 30 matches** in the background (summaries first for fast startup, timelines for the last 10 + lazy-fetched on demand when opening older games). Includes a **"Cargar más historial"** button to progressively pull older matches respecting Riot API rate limits.
- **Queue Awareness:** Keeps `queue_id` on every match; `personal_skill_score` weights Ranked Solo/Duo, Flex, and Clash higher than Normal Draft (configurable toggle in Settings).
- **LCU Lockfile & WebSocket:** Locates League Client lockfile (standard Windows paths + process inspection fallback for custom install drives). Connects to LCU WebSocket (`wss://127.0.0.1:<port>/`, Basic auth, local cert pinned to Riot's bundled root cert or localhost-only bypass strictly for `127.0.0.1`).
- Subscribes to:
  - `lol-gameflow/v1/gameflow-phase` (`None`, `Lobby`, `Matchmaking`, `ChampSelect`, `InProgress`, `EndOfGame`, `PreEndOfGame`, `WaitingForStats`)
  - `lol-champ-select/v1/session` (bans, picks, hovers, `assignedPosition`, `localPlayerCellId`, `timer`)
  - `lol-lobby/v2/lobby` (premade party member `puuid`/`riotId` for Duo/Flex/Clash — never unknown SoloQ allies)
- **1-click Rune Import:** `GET /lol-perks/v1/pages` → finds/creates a single dedicated editable page named `LoLCoach` (never deletes user's custom pages) → `PUT`/`POST` with selected rune IDs.

#### C. Deterministic Draft Scoring Engine (Rust)
For each eligible champion in the target role (plus viable off-role flex picks when data exists), excludes banned/picked champions and computes a transparent weighted score (`0–100`):

- **`counter_score`:** Empirical-Bayes smoothed winrate delta against revealed enemy champions (highest weight on likely lane opponent, secondary weight on rest of enemy team).
- **`synergy_score`:** Empirical-Bayes smoothed pairwise synergy with revealed allies + team composition balance heuristics (AD/AP damage mix, engage/frontline presence, waveclear, peel/CC).
- **`meta_score`:** Blended patch strength from recent high-Elo `Match-V5` + pro presence/winrate (Oracle's Elixir / Leaguepedia). Low-sample pro picks are dampened.
- **`personal_skill_score`:** Combines log-scaled champion mastery points/level, recency (last played), personal match count, and personal winrate smoothed toward role baseline so 1-0 fluke picks don't outrank proven mains.
- **Flex / Team Optimizer Mode:** When ≥2 roster friends are detected in the same party lobby (Flex/Clash), evaluates valid role-to-champion assignments for the friends' unpicked slots and surfaces the top 3 team pick/swap plans.
- **Output:** Ranked candidate list with full numeric breakdown per factor, confidence level (`high` / `medium` / `low` based on sample size), and data source badges (`Pro`, `High-Elo`, `Personal`).
- Also supports a **Manual Draft Simulator** when the LoL client is closed.

#### D. Dynamic Builds & Runes Engine (Rust)
- Selects best-performing baseline rune page, summoner spells, and core items from `recommended_builds` (preferring enemy-specific matchup rows when sample size meets threshold, falling back to general role rows).
- Applies deterministic situational flags from the enemy comp:
  - Heavy AP or AD skew → defensive boot/resistance swaps
  - High healing/omnivamp enemies → anti-heal component note
  - Multiple tanks/bruisers → `% pen` / `% max-HP` note
  - Heavy hard CC → tenacity / QSS / Cleanse note

#### E. Post-Game Macro & Phase Analyzer (Rust)
- Triggered automatically when gameflow hits `EndOfGame`/`WaitingForStats` (with retry backoff until `Match-V5` returns the match + timeline), or manually on any match in history.
- Caches match summary + compact timeline events in `user.db` permanently.
- Computes structured metrics across phases:
  - **Early / Laning (0–14m):** CS@10, CS/min, gold@10 & @14 diff vs lane opponent, XP diff, solo kills/deaths, **gank deaths pre-10m** (proximity of enemy jungler/roamer in timeline frame), turret plates.
  - **Mid Game (14–25m):** Kill participation %, objective participation (Drakes, Voidgrubs, Herald, Baron/Atakhan when present), isolated deaths, gold lead conversion.
  - **Late Game (25m+):** High-cost deaths (dying within 60s before major objective spawn), teamfight damage share, isolated deaths.
  - **Vision & Economy:** vision score/min, wards placed/cleared, control wards bought, item completion timings, build adaptation check vs enemy comp.
- Benchmarks each metric against `role_benchmarks` (**same Elo tier on `LA1` / local region** as primary reference, plus optional toggle to compare against **`KR`/`EUW1` Master+** and personal historical average) and returns **top 3 strengths** + **top 3 priority leaks** with exact timestamps and numeric deltas.

#### F. Hybrid AI Coach Layer (Gemini API — BYOK)
- Calls Gemini REST API (default `gemini-2.5-flash`, configurable in settings) **only with compact structured JSON** produced by the deterministic engines.
- **System prompt invariants:** respond in concise Spanish; reference only facts/numbers present in the input JSON; never invent winrates, counters, or events; clearly mark low-sample caveats.
- **Draft mode:** on-demand button (saves quota and avoids distracting during short pick timers) returning 2–3 crisp bullets explaining *why* the top pick fits + key lane win condition.
- **Post-game mode:** generates phase-by-phase coaching summary + 1 concrete focus goal for the next match; cached in `post_game_reports` so re-opening never re-calls the API.
- **Graceful degradation:** If no Gemini key is configured or the API fails/hits quota, every deterministic table, score, build, rune import, and post-game breakdown still works 100%.

### 5.5 Security, Key Management & Sharing
- **OS Keyring (`keyring` crate / Windows Credential Manager):** Stores each user's personal **Riot API Key** and optional **Gemini API Key**. Never stored in plaintext JSON, git, or compiled binaries.
- **Direct BYOK Mode (v1):** Each friend generates their own free Personal Riot API Key on `developer.riotgames.com` and pastes it once during onboarding. (A Cloudflare Worker proxy is explicitly deferred unless the group grows beyond ~5 friends.)
- **Friend Onboarding (Spanish guided wizard):** First launch guides the user through:
  1. Selecting region (default `LA1` / LAN) and entering Riot ID (`Nombre#TAG`),
  2. Pasting their free Riot Personal API Key (with inline step-by-step instructions & link + test-connection button),
  3. Optionally pasting a free Gemini API Key (`gemini-2.5-flash` coach explanations),
  4. Kicking off the background 30-match + mastery sync.

### 5.6 Resilience & Error States
- LoL Client closed → offline mode showing match history, post-game reports, friends roster, and manual draft simulator.
- Riot API `429` → token bucket queue respecting `Retry-After` header; cached matches never re-fetched.
- Missing/invalid `timeline` (e.g., remakes/modes without timeline) → gracefully skip phase metrics and display clear notice.
- Custom/non-SR modes (ARAM, Arena) → disable ranked draft scoring cleanly rather than showing misleading SR stats.

## 6. Phased Delivery Plan

1. **Phase 1 — Foundation & Data Pipeline:** Monorepo scaffold (`apps/desktop` Tauri v2 + `pipeline/` Python), build real `snapshot.db` from Data Dragon + Leaguepedia Cargo API + bounded incremental `Match-V5` sampling (`KR`/`EUW1` Master+, `LA1` Master+ & Elo benchmarks), public GitHub Actions workflow, desktop snapshot downloader + manual draft simulator UI.
2. **Phase 2 — Onboarding, LCU Live Integration & History Sync:** Guided Spanish onboarding (with Riot Personal Key helper), `keyring` storage, lockfile reader, WebSocket gameflow/champ-select/lobby listeners, resumable 30-match + mastery sync, friends roster & premade detection, 1-click rune page import.
3. **Phase 3 — Draft Engine, Team Optimizer & Dynamic Builds:** Empirical-Bayes draft scoring, AD/AP/frontline comp balance, Flex/Clash team swap optimizer, situational build modifiers, on-demand Gemini draft explanation.
4. **Phase 4 — Post-Game Macro Analyzer & AI Coach:** End-of-game auto-fetch, `Match-V5` + `Timeline` phase-by-phase breakdown, dual benchmarks (`LA1` same-Elo vs `KR`/`EUW1` Master+), Gemini coaching reports cached in `user.db`, historical trend view & "load more history".
5. **Phase 5 — Sharing & Polish:** Windows installer `.exe` build (Tauri bundler), update check against public GitHub Releases, README for friends (including Riot Personal Key guide).

## 7. Explicit Design Calls & What's Left to the Builder

### Calls made in this doc (for user review)
- **Desktop runtime:** Tauri v2 (Rust backend + React/TypeScript/Vite frontend); Python restricted to GitHub Actions ETL so the `.exe` stays lightweight.
- **Database split:** Read-only replaceable `snapshot.db` vs. mutable local `user.db`.
- **Pipeline sources:** Leaguepedia Cargo API as primary unattended pro source (rolling 30 days / 2–3 patches) + optional Oracle's Elixir CSV enrichment; `KR`/`EUW1` Master+ for global meta/builds + `LA1` Master+ and user's Elo tier for local benchmarks.
- **History sync depth:** 30 recent matches on onboarding (timelines for last 10 + lazy-fetch on older games) with resumable background queue and "load more" button; `queue_id` tracked so Ranked/Flex/Clash weigh higher than Normal Draft.
- **Riot API mode:** Direct BYOK (Personal Key per user, stored in Windows Credential Manager); proxy deferred.
- **AI model default:** `gemini-2.5-flash` (configurable) invoked with compact deterministic JSON only; draft explanations are on-demand to stay fast & preserve quota.
- **Rune import safety:** Updates only a single dedicated `LoLCoach` rune page.
- **Supported queues:** Summoner's Rift (Ranked Solo/Duo, Flex, Clash, Normal Draft); non-SR queues show clear fallback.
- **Project directory:** `C:\Users\orteg\.gemini\antigravity\scratch\lol-coach`.

### Left to the builder
- Exact UI visual design system, colors, typography, and layout (use `anti-slop-design` / `frontend-design` skills during implementation).
- Exact empirical-Bayes pseudo-count smoothing constants (`m`), sample-size confidence thresholds, and default scoring weights (all exposed in settings for tuning).
- Exact compression format/crate choice (`zstd` vs `gzip`) and GitHub Actions cron schedule (daily recommended; faster refresh on patch day).
- Exact `Match-V5` daily sampling batch sizes per region/tier to stay comfortably within Personal Key rate limits while accumulating meaningful patch sample sizes.
- Exact `LA1` Elo tier buckets configured in `pipeline/config.yaml` (updated once user confirms their exact current rank/friends' ranks).
