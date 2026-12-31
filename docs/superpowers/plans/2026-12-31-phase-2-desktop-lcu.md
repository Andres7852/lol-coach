# LoL AI Coach — Phase 2: Desktop Shell, Combined Account Link, LCU Live & History Sync Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the `Tauri v2` (Rust + React/TypeScript/Vite) Windows desktop app with `snapshot.db` atomic sync, OS keyring onboarding (Riot Personal Key + optional Gemini Key), **combined account linking** (primary: live `LCU` session verification; fallback: `Riot ID` via `account-v1`), resumable 30-match + mastery sync, premade lobby detection, and 1-click safe rune page import (`LoLCoach`).

**Architecture:** `apps/desktop/src-tauri` exposes typed Tauri commands backed by small single-responsibility Rust modules (`db.rs`, `keyring_store.rs`, `snapshot_sync.rs`, `riot_api.rs`, `lcu.rs`, `account_link.rs`, `sync_service.rs`). Frontend (`apps/desktop/src`) uses React + TypeScript + Vite with intentional dark gaming-coach aesthetics (`anti-slop-design` + `frontend-design` skills) consuming Tauri `invoke` / event streams. All unit tests run offline via injected HTTP/LCU traits and temp SQLite files.

**Tech Stack:** Rust (stable MSVC), `tauri` v2, `rusqlite` (bundled), `reqwest` (rustls), `tokio`, `tokio-tungstenite`, `keyring` (Windows Credential Manager), `zstd`, `sha2`, `serde`, React 19, TypeScript, Vite, Vitest.

**Spec:** [2026-12-31-lol-ai-coach-design.md](../specs/2026-12-31-lol-ai-coach-design.md)

## Global Constraints

- Strictly Riot ToS compliant: zero game memory reads, zero de-anonymization of random SoloQ allies (`Ally 1..5`), zero mid-game tactical alerts or cooldown timers.
- Combined account linking:
  - **Primary (LoL client open):** `GET /lol-summoner/v1/current-summoner` on local LCU (`127.0.0.1:<port>`) verifies the logged-in account (`puuid`, `gameName#tagLine`, `profileIconId`, `summonerLevel`) automatically.
  - **Fallback (LoL client closed):** User enters Riot ID (`Nombre#TAG`) + Region (default `LA1`); verified via Riot `account-v1` → `puuid`.
  - When both are available, warn clearly if the LCU-logged-in `puuid` differs from the saved Riot ID and offer a 1-click switch.
- Secrets (`riot_api_key`, `gemini_api_key`) live exclusively in Windows Credential Manager via `keyring`; never stored in SQLite, JSON, localStorage, or git.
- `user.db` stores mutable local state separately from read-only `snapshot.db`; completed `Match-V5` matches are immutable and never re-fetched.
- Rune import edits/creates **only** one dedicated page named `LoLCoach` (never deletes user custom pages).
- Initial sync pulls **30 recent match summaries** in the background (timelines for the last **10**, lazy-fetched on older matches) plus `champion-mastery-v4` and `league-v4` rank; includes a resumable **"Cargar más historial"** trigger.
- Frontend copy in clean Spanish matching the user's locale (`es_MX`).

## Review Focus

1. **LCU lockfile missing, stale (crashed client), or custom install drive:** Lockfile parser must handle malformed content and unreachable ports cleanly, falling back to `Offline` status without panicking or blocking UI.
2. **Self-signed LCU TLS strictly scoped to `127.0.0.1`:** Custom TLS client allowing Riot's self-signed localhost certificate must **never** be reused for external HTTPS requests (`api.riotgames.com`, GitHub Releases, Gemini API).
3. **Ranked Solo/Duo anonymity in `champ-select`:** `session` parsing must ignore/scrub non-premade ally identities and resolve Riot IDs **only** for premade party members present in `/lol-lobby/v2/lobby` and matched against `friends_roster`.
4. **Rune page limit reached in LoL client (e.g., max editable pages):** If no `LoLCoach` page exists and `POST /lol-perks/v1/pages` is rejected because all slots are full, return a clear typed error explaining the user needs 1 free slot (never overwrite another page).
5. **Account mismatch when LCU opens with a smurf/different account:** Combined linker must preserve the saved primary profile's cached history under its own `puuid` in `user.db` and surface a non-destructive switch/add-account prompt.

---

## File Structure

```text
apps/desktop/
├── package.json
├── vite.config.ts
├── tsconfig.json
├── index.html
├── src/
│   ├── main.tsx
│   ├── App.tsx
│   ├── styles/tokens.css              # Cohesive OKLCH palette & typography
│   ├── lib/tauri.ts                   # Typed wrappers over invoke() + event listeners
│   ├── lib/types.ts                   # Shared TS interfaces matching Rust structs
│   ├── components/
│   │   ├── Sidebar.tsx
│   │   ├── ConnectionBadge.tsx        # LCU Live / Offline + Active Riot ID + Patch freshness
│   │   └── OnboardingModal.tsx        # Guided Spanish BYOK setup (Riot Key guide + Gemini optional)
│   └── views/
│       ├── HomeView.tsx               # Account summary, rank, mastery top picks, recent 30 matches
│       ├── DraftView.tsx              # Live champ-select status / manual simulator shell (Plan 3 expands)
│       ├── FriendsView.tsx            # Friends roster CRUD + premade detection
│       └── SettingsView.tsx           # Region, Riot ID, keyring status, snapshot URL, sync controls
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/default.json
    └── src/
        ├── main.rs
        ├── lib.rs                     # Tauri builder, managed state, registered commands
        ├── user_db.rs                 # user.db SQLite schema & CRUD (settings, roster, profiles, mastery, matches)
        ├── keyring_store.rs           # OS keyring wrapper (Riot & Gemini keys)
        ├── snapshot_sync.rs           # Public GitHub Releases manifest check, SHA-256 verify, zstd atomic swap
        ├── riot_api.rs                # Async rate-limited Riot client (account-v1, league-v4, mastery-v4, match-v5)
        ├── lcu.rs                     # Lockfile discovery, 127.0.0.1 HTTPS/WS client, champ-select/lobby parser, LoLCoach rune import
        ├── account_link.rs            # Combined linker (LCU primary + Riot ID fallback + mismatch detection)
        └── sync_service.rs            # Resumable 30-match + lazy timeline + friends pool background sync
```

---

### Task 1: Desktop Scaffold (`Tauri v2` + React/TS/Vite) & Design Tokens

**Files:**
- Create: `apps/desktop/package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src/styles/tokens.css`, `src/main.tsx`

- [ ] **Step 1:** Verify prerequisites installed (`rustc`, `cargo`, MSVC `cl.exe`, `WebView2`).
- [ ] **Step 2:** Scaffold minimal `Tauri v2` + Vite React TS project under `apps/desktop/` using `pnpm` (no bloat templates).
- [ ] **Step 3:** Add Rust crates (`tauri`, `rusqlite`, `reqwest`, `tokio`, `tokio-tungstenite`, `keyring`, `zstd`, `sha2`, `serde`, `serde_json`, `thiserror`, `futures-util`).
- [ ] **Step 4:** Verify `cargo check` and `pnpm build` succeed cleanly.
- [ ] **Step 5:** Commit `feat(desktop): scaffold tauri v2 app shell and dependencies`.

---

### Task 2: `user.db` Schema, Settings & OS Keyring Store

**Files:**
- Create: `apps/desktop/src-tauri/src/user_db.rs`
- Create: `apps/desktop/src-tauri/src/keyring_store.rs`

**Interfaces:**
- Produces:
  - `init_user_db(conn: &Connection) -> Result<()>` (tables: `settings`, `friends_roster`, `summoner_profiles`, `champion_mastery_cache`, `matches`, `match_timelines`, `post_game_reports`, `draft_history`)
  - CRUD helpers for settings, profiles, mastery, friends roster, immutable matches, and lazy timelines
  - `SecretStore` trait (`get_secret`, `set_secret`, `delete_secret`) with `OsKeyringStore` impl + `InMemorySecretStore` for tests.

- [ ] **Step 1:** Write failing Rust unit tests for idempotent schema init, immutable match insert (`INSERT OR IGNORE`), mastery upsert, and `friends_roster` CRUD.
- [ ] **Step 2:** Run `cargo test user_db` (confirm RED).
- [ ] **Step 3:** Implement `user_db.rs` and `keyring_store.rs`.
- [ ] **Step 4:** Run `cargo test user_db keyring_store` (confirm GREEN).
- [ ] **Step 5:** Commit `feat(desktop): add user.db schema and os keyring store`.

---

### Task 3: Snapshot Sync (`manifest.json` + SHA-256 + `zstd` Atomic Swap)

**Files:**
- Create: `apps/desktop/src-tauri/src/snapshot_sync.rs`

**Interfaces:**
- Produces:
  - `SnapshotManifest` struct matching Phase 1 `manifest.json`
  - `sync_snapshot_if_newer(manifest_url: &str, data_dir: &Path, client: &reqwest::Client) -> Result<SyncStatus, SnapshotError>`
  - `read_local_snapshot_meta(snapshot_path: &Path) -> Result<Option<SnapshotMeta>>`

- [ ] **Step 1:** Write failing tests covering newer version atomic swap, same version no-op, SHA-256 mismatch rejection leaving old `snapshot.db` intact, and offline fallback.
- [ ] **Step 2:** Run `cargo test snapshot_sync` (confirm RED).
- [ ] **Step 3:** Implement `snapshot_sync.rs` using external HTTPS client (strict TLS), temp file + verify SHA-256 + zstd decompress + SQLite `integrity_check` + atomic rename.
- [ ] **Step 4:** Run `cargo test snapshot_sync` (confirm GREEN).
- [ ] **Step 5:** Commit `feat(desktop): add atomic snapshot downloader with sha256 verification`.

---

### Task 4: Async Rate-Limited Riot API Client (`reqwest`)

**Files:**
- Create: `apps/desktop/src-tauri/src/riot_api.rs`

**Interfaces:**
- Produces:
  - `platform_to_routing(platform: &str) -> Result<&'static str, RiotApiError>`
  - `RiotApiClient`: `account_by_riot_id`, `league_entries_by_puuid`, `champion_masteries`, `match_ids_by_puuid`, `match_by_id`, `match_timeline_by_id`
  - Dual sliding-window limiter (`18/s`, `95/2m`), `Retry-After` handling on `429`, explicit `AuthRejected` on `401`/`403`, key scrubbed from all error messages.

- [ ] **Step 1:** Write failing tests (mocked HTTP via `axum`/`wiremock` or injectable transport) for routing map, `429` retry, `401`/`403` auth error, `404` -> `None`, and secret scrubbing.
- [ ] **Step 2:** Run `cargo test riot_api` (confirm RED).
- [ ] **Step 3:** Implement `riot_api.rs`.
- [ ] **Step 4:** Run `cargo test riot_api` (confirm GREEN).
- [ ] **Step 5:** Commit `feat(desktop): add async rate-limited riot api client`.

---

### Task 5: LCU Live Connector, Anonymity Guard & Safe `LoLCoach` Rune Import

**Files:**
- Create: `apps/desktop/src-tauri/src/lcu.rs`

**Interfaces:**
- Produces:
  - `LockfileInfo`, `parse_lockfile(content: &str) -> Result<LockfileInfo, LcuError>`
  - `discover_lockfile(candidate_paths: &[PathBuf]) -> Option<LockfileInfo>`
  - `LcuClient` (strictly scoped to `https://127.0.0.1:<port>` with self-signed TLS bypass **only** for localhost):
    - `get_current_summoner() -> Result<LcuSummoner, LcuError>`
    - `get_local_masteries() -> Result<Vec<MasteryEntry>, LcuError>`
    - `get_gameflow_phase() -> Result<GameflowPhase, LcuError>`
    - `get_champ_select_session() -> Result<Option<SanitizedChampSelect>, LcuError>` (strips non-premade ally identities)
    - `get_lobby_premade_members() -> Result<Vec<LobbyMember>, LcuError>`
    - `import_rune_page(page: &RunePagePayload) -> Result<RuneImportOutcome, LcuError>` (manages **only** the `LoLCoach` page)
  - Background watcher emitting `lcu-phase-changed`, `lcu-champ-select`, and `lcu-account-changed` Tauri events.

- [ ] **Step 1:** Write failing tests for lockfile parsing (valid/corrupt/empty), champ-select sanitization (hiding random SoloQ allies), lobby premade matching, and `LoLCoach` rune page create/update/slot-limit-full error handling (never touching other pages).
- [ ] **Step 2:** Run `cargo test lcu` (confirm RED).
- [ ] **Step 3:** Implement `lcu.rs`.
- [ ] **Step 4:** Run `cargo test lcu` (confirm GREEN).
- [ ] **Step 5:** Commit `feat(desktop): add lcu live connector, anonymity guard, and LoLCoach rune import`.

---

### Task 6: Combined Account Linker & Resumable 30-Match Sync Service

**Files:**
- Create: `apps/desktop/src-tauri/src/account_link.rs`
- Create: `apps/desktop/src-tauri/src/sync_service.rs`

**Interfaces:**
- Produces:
  - `resolve_active_account(lcu: Option<LcuSummoner>, saved: Option<SavedAccount>, riot: Option<&RiotApiClient>) -> ActiveAccountState` (`VerifiedLcu`, `LinkedRiotId`, `Mismatch { lcu, saved }`, `Unlinked`)
  - `sync_account_data(db, riot, puuid, platform, count: 30, timeline_depth: 10)` (background task emitting `sync-progress` events; skips already-cached `match_id`s; supports `load_more_matches(offset)` and `ensure_match_timeline(match_id)`)
  - `sync_friend_pool(db, riot, riot_id, platform)` for Flex/Clash premade pools.

- [ ] **Step 1:** Write failing tests for all 4 `ActiveAccountState` transitions (including smurf/mismatch preserving existing profile data), immutable match cache skipping re-fetches, and timeline depth limit (`10` eager + lazy on demand).
- [ ] **Step 2:** Run `cargo test account_link sync_service` (confirm RED).
- [ ] **Step 3:** Implement `account_link.rs` and `sync_service.rs`.
- [ ] **Step 4:** Run `cargo test account_link sync_service` (confirm GREEN).
- [ ] **Step 5:** Commit `feat(desktop): add combined lcu/riot-id account linker and resumable sync service`.

---

### Task 7: Spanish Desktop UI (Onboarding, Home, Draft Shell, Friends, Settings)

**Files:**
- Create: `apps/desktop/src/lib/types.ts`, `src/lib/tauri.ts`
- Create: `src/components/Sidebar.tsx`, `ConnectionBadge.tsx`, `OnboardingModal.tsx`
- Create: `src/views/HomeView.tsx`, `DraftView.tsx`, `FriendsView.tsx`, `SettingsView.tsx`
- Modify: `src/App.tsx`

- [ ] **Step 1:** Wire `tauri::generate_handler!` commands in `src-tauri/src/lib.rs` and typed wrappers in `src/lib/tauri.ts`.
- [ ] **Step 2:** Build cohesive dark UI (`anti-slop-design` + `frontend-design` standards: OKLCH tokens, crisp typography, no generic neon slop) with:
  - Live LCU/Offline badge, active account (`Verificada por Cliente LoL` vs `Vinculada por Riot ID`), mismatch switch banner, and patch-freshness pill.
  - Guided Spanish **Onboarding Modal** with step-by-step instructions to get a free Riot Personal Key + test connection button + optional Gemini key.
  - **HomeView:** Rank (SoloQ/Flex), top champion masteries, recent 30 matches list with **"Cargar más historial"** button and sync progress bar.
  - **DraftView:** Live champ-select state (bans, ally/enemy picks, assigned role, detected premade friends) or offline manual selector shell.
  - **FriendsView:** Add/edit/remove Flex/Clash friends (`Nombre#TAG`), preferred roles, sync pool button.
  - **SettingsView:** Region (`LA1` default), keyring status (never prints raw keys), snapshot release URL, manual sync trigger.
- [ ] **Step 3:** Run `pnpm build`, `pnpm exec vitest run` (for frontend state/helper tests), and `cargo test`.
- [ ] **Step 4:** Commit `feat(desktop): add spanish desktop ui with combined account link and onboarding`.

---

### Task 8: Final Verification & Code Review

- [ ] **Step 1:** Run full test suites: `cargo test` (in `apps/desktop/src-tauri`), `pnpm build` (in `apps/desktop`), and `py -m pytest tests/pipeline -q`.
- [ ] **Step 2:** Dispatch `code-reviewer` + `security-reviewer` on the Phase 2 branch (focusing on localhost TLS isolation, keyring handling, Ranked anonymity, rune page safety, and key scrubbing).
- [ ] **Step 3:** Fix Critical/Important findings via TDD and commit.
