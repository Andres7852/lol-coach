# LoL AI Coach — Phase 1: Data Pipeline & Snapshot Builder Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build and verify the automated Python ETL pipeline (`pipeline/`) and GitHub Actions workflow that produces a versioned, SHA-256-verified `snapshot.db.zst` + `manifest.json` from Data Dragon, Leaguepedia Cargo API, optional Oracle's Elixir CSV, and incremental Riot `Match-V5` sampling (`KR`/`EUW1` Master+ and `LA1` Master+ / Elo-matched benchmarks).

**Architecture:** Modular Python 3.12+ ETL package under `pipeline/` orchestrated by `build_snapshot.py` and executed daily on a **public** GitHub Actions runner (zero Python runtime ever bundled into the desktop app). Accumulated raw match aggregates persist across daily runs via a rolling JSON/SQLite cache artifact so sample sizes grow every day within Riot Personal Key rate limits (20 req/s, 100 req/2 min).

**Tech Stack:** Python 3.12+ (runs cleanly on local Python 3.14 too), `httpx`, `pyyaml`, `zstandard`, `sqlite3` (stdlib), `pytest`, GitHub Actions (public repo).

**Spec:** [2026-12-31-lol-ai-coach-design.md](../specs/2026-12-31-lol-ai-coach-design.md)

## Global Constraints

- Strictly Riot ToS compliant: official endpoints only (`account-v1`, `summoner-v4`, `league-v4`, `champion-mastery-v4`, `match-v5`), Data Dragon, Leaguepedia Cargo API, optional Oracle's Elixir CSV.
- Never commit API keys, tokens, or personal match histories to the public repository; read `RIOT_API_KEY` from environment only.
- Riot API rate limits respected globally via token bucket: max `20 req/s`, `100 req/2 min`, honoring `Retry-After` on HTTP `429`.
- Full platform-to-routing mapping required: `LA1`/`LA2`/`NA1`/`BR1` → `americas`, `EUW1`/`EUN1` → `europe`, `KR`/`JP1` → `asia`.
- Default sampling regions: `KR` + `EUW1` (`MASTER`, `GRANDMASTER`, `CHALLENGER`) for global meta/builds; `LA1` (`MASTER+` + configurable Elo tier buckets in `pipeline/config.yaml`) for local benchmarks.
- Output artifact: `snapshot.db.zst` + `manifest.json` matching the exact read-only SQLite schema from Spec Section 5.3.

## Review Focus

1. **HTTP `429` / `Retry-After` and transient `5xx` from Riot API:** Client must sleep for `Retry-After` (with fallback exponential backoff), retry up to 3 times, and return partial accumulated results cleanly on unrecoverable failure rather than discarding already-fetched matches.
2. **Remakes and short/corrupted matches (`gameDuration < 300` or missing `timeline` frames):** Must be filtered out before computing `CS@10`, `GD@10/14`, `deaths_pre10`, or build order so no division-by-zero or skewed benchmark averages enter `snapshot.db`.
3. **Leaguepedia patch format mismatches (`"16.1"` vs `"16.1.1"` vs `"16.01"`):** Normalization helper must map all patch strings to `major.minor` (e.g., `"16.1"`) and handle empty or paginated Cargo API responses cleanly.
4. **Missing/invalid `teamPosition` or non-Summoner's Rift queues (`queueId` not in `{420, 440, 700, 400}`):** Aggregator must skip non-SR queues and blank/invalid positions instead of inserting bogus roles into `matchup_stats` or `synergy_stats`.
5. **Partial/corrupted snapshot write:** `build_snapshot.py` must write to a temporary file, run SQLite `PRAGMA integrity_check`, compute SHA-256 of the compressed output, and atomically rename into `dist/` only after passing verification.

## Multi-Plan Roadmap (Reference)

This project is split into 4 independently testable plans:
- **Plan 1 (this document):** `pipeline/` ETL + SQLite snapshot schema + GitHub Actions workflow.
- **Plan 2 (next):** Install Rust (`rustup` + VS Build Tools), scaffold `apps/desktop` (`Tauri v2` + React/TS), snapshot syncer, onboarding wizard (BYOK Riot/Gemini keys in Windows Credential Manager), and LCU live connector + rune import.
- **Plan 3:** Deterministic Draft Scoring Engine, Flex/Clash Team Optimizer, Dynamic Builds engine, and on-demand Gemini draft explanation.
- **Plan 4:** Post-Game `Match-V5` + `Timeline` phase analyzer, dual benchmarks (`LA1` same-Elo vs `KR`/`EUW1` Master+), cached Gemini coaching reports, and Windows `.exe` release packaging.

## File Structure

```text
lol-coach/
├── .github/workflows/update-snapshot.yml   # Daily scheduled build & GitHub Release publish
├── pipeline/
│   ├── __init__.py
│   ├── config.yaml                         # Regions, Elo buckets, queue IDs, pro leagues, batch limits
│   ├── requirements.txt                    # Runtime & dev deps (httpx, pyyaml, zstandard, pytest)
│   ├── schema.py                           # SQLite DDL matching Spec 5.3 + integrity helper
│   ├── normalize.py                        # Patch normalization, platform->routing map, role validation
│   ├── riot_client.py                      # Rate-limited async/sync httpx client with 429/5xx retry
│   ├── ingest_ddragon.py                   # Localized (es_MX + en_US) champions, items, runes, spells
│   ├── ingest_pro.py                       # Leaguepedia Cargo API fetcher + optional Oracle's Elixir CSV loader
│   ├── ingest_matches.py                   # Incremental Match-V5 sampler (global Master+ & LA1 Elo benchmarks)
│   ├── aggregate.py                        # Pure functions: stats, matchups, synergies, builds, benchmarks
│   └── build_snapshot.py                   # Orchestrator -> snapshot.db.zst + manifest.json (atomic)
└── tests/pipeline/
    ├── conftest.py
    ├── test_schema.py
    ├── test_normalize.py
    ├── test_riot_client.py
    ├── test_ingest_ddragon.py
    ├── test_ingest_pro.py
    ├── test_aggregate.py
    └── test_build_snapshot.py
```

---

### Task 1: Project Scaffold, Config, Normalization & SQLite Schema

**Files:**
- Create: `pipeline/__init__.py`
- Create: `pipeline/config.yaml`
- Create: `pipeline/requirements.txt`
- Create: `pipeline/normalize.py`
- Create: `pipeline/schema.py`
- Test: `tests/pipeline/test_normalize.py`
- Test: `tests/pipeline/test_schema.py`

**Interfaces:**
- Produces:
  - `normalize_patch(raw: str) -> str | None`
  - `platform_to_routing(platform: str) -> str`
  - `normalize_role(raw_pos: str) -> str | None` (returns one of `"TOP" | "JUNGLE" | "MIDDLE" | "BOTTOM" | "UTILITY"`)
  - `ALLOWED_SR_QUEUES: frozenset[int]` (`{400, 420, 440, 700}`)
  - `SCHEMA_VERSION: int` (`1`)
  - `init_snapshot_db(conn: sqlite3.Connection) -> None`
  - `verify_snapshot_db(path: Path) -> bool`

- [ ] **Step 1: Initialize git repo & Python dependencies**

Run:
```powershell
Set-Location "C:\Users\orteg\.gemini\antigravity\scratch\lol-coach"
git init
```
Create `pipeline/requirements.txt` with `httpx>=0.27`, `pyyaml>=6.0`, `zstandard>=0.22`, `pytest>=8.0`.
Create `pipeline/config.yaml` defining:
- `primary_locale: "es_MX"`, `fallback_locale: "en_US"`
- `global_high_elo_regions: ["KR", "EUW1"]`
- `local_region: "LA1"`
- `local_benchmark_tiers: ["EMERALD", "PLATINUM", "GOLD"]` (placeholder editable to match user's exact rank)
- `pro_leagues: ["LCK", "LPL", "LEC", "LTA North", "LTA South", "LCS"]`
- `pro_lookback_days: 30`
- `max_matches_per_region_run: 150`
- `min_game_duration_sec: 300`

- [ ] **Step 2: Write failing tests for `normalize.py` and `schema.py`**

In `tests/pipeline/test_normalize.py`:
- `test_normalize_patch_variants()`: asserts `"16.1.1" -> "16.1"`, `"16.01" -> "16.1"`, `"16.1" -> "16.1"`, `"" -> None`, `"invalid" -> None`.
- `test_platform_to_routing_all_supported()`: asserts `LA1/LA2/NA1/BR1 -> "americas"`, `EUW1/EUN1 -> "europe"`, `KR/JP1 -> "asia"`, and unknown raises `ValueError`.
- `test_normalize_role_variants()`: asserts `"TOP"/"Top" -> "TOP"`, `"UTILITY"/"SUPPORT" -> "UTILITY"`, `"MIDDLE"/"MID" -> "MIDDLE"`, `"BOTTOM"/"ADC" -> "BOTTOM"`, `""/"UNKNOWN" -> None`.

In `tests/pipeline/test_schema.py`:
- `test_init_snapshot_db_creates_all_spec_tables()`: initializes an in-memory DB and asserts all 9 tables exist: `meta`, `champions`, `items`, `runes`, `summoner_spells`, `champion_role_stats`, `matchup_stats`, `synergy_stats`, `recommended_builds`, `role_benchmarks` (10 tables total!).
- `test_matchup_and_synergy_have_patch_column()`: inspects `PRAGMA table_info(matchup_stats)` and `PRAGMA table_info(synergy_stats)` to confirm `patch` column exists.
- `test_verify_snapshot_db_rejects_corrupt_file(tmp_path)`: writes random bytes to a file and asserts `verify_snapshot_db(path) is False`; asserts `True` for a valid initialized DB file.

- [ ] **Step 3: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_normalize.py tests/pipeline/test_schema.py -v`
Expected: FAIL (`ModuleNotFoundError`).

- [ ] **Step 4: Implement `pipeline/normalize.py` and `pipeline/schema.py`**

Implement the exact signatures listed in Interfaces. Define `SCHEMA_VERSION = 1` and all 10 tables from Spec Section 5.3 with composite primary keys and indexes on `(champ_id, role)` and `(patch, region_group, elo_tier)` for fast desktop queries.

- [ ] **Step 5: Run tests to verify pass**

Run: `py -m pytest tests/pipeline/test_normalize.py tests/pipeline/test_schema.py -v`
Expected: PASS.

- [ ] **Step 6: Commit**

```powershell
git add docs pipeline tests
git commit -m "feat(pipeline): scaffold config, normalizers, and snapshot sqlite schema"
```

---

### Task 2: Rate-Limited Riot API Client

**Files:**
- Create: `pipeline/riot_client.py`
- Test: `tests/pipeline/test_riot_client.py`

**Interfaces:**
- Produces:
  - `class RiotClientError(RuntimeError)`
  - `class RiotRateLimitedError(RiotClientError)`
  - `class RiotClient`:
    - `__init__(self, api_key: str, *, burst_per_sec: int = 18, per_two_min: int = 95, max_retries: int = 3, transport: httpx.BaseTransport | None = None, sleep_fn: Callable[[float], None] = time.sleep)`
    - `get_json(self, url: str) -> dict | list | None` (returns `None` on `404`)
    - `close(self) -> None`
    - Context manager support (`__enter__`, `__exit__`).

- [ ] **Step 1: Write failing tests**

In `tests/pipeline/test_riot_client.py` (using `httpx.MockTransport` and fake `sleep_fn` recording delays — zero real network calls!):
- `test_retries_on_429_respects_retry_after()`: mock returns `429` with `Retry-After: 4`, then `200 {"ok": True}`; assert `sleep_calls` contains `4.0` and result is `{"ok": True}`.
- `test_retries_on_503_with_exponential_backoff()`: mock returns `503` twice, then `200`; assert 2 sleeps recorded and `200` payload returned.
- `test_raises_after_exhausted_429_retries()`: mock always returns `429`; assert `RiotRateLimitedError` raised after `max_retries`.
- `test_returns_none_on_404()`: mock returns `404`; assert `None` returned without sleeping.
- `test_never_leaks_api_key_in_error_message()`: mock returns `403`; assert raised `RiotClientError` message does not contain the secret key string.
- `test_sliding_window_throttles_burst()`: verifies `burst_per_sec` triggers sleep before exceeding limit.

- [ ] **Step 2: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_riot_client.py -v`
Expected: FAIL.

- [ ] **Step 3: Implement `pipeline/riot_client.py`**

Use a monotonic-clock sliding window deque for both `1s` and `120s` limits (defaulting slightly under Riot's `20/1s` and `100/2m` caps for safety margin). Attach `X-Riot-Token` header on requests; scrub key from all exception messages and logs.

- [ ] **Step 4: Run tests to verify pass**

Run: `py -m pytest tests/pipeline/test_riot_client.py -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add pipeline/riot_client.py tests/pipeline/test_riot_client.py
git commit -m "feat(pipeline): add rate-limited riot api client with 429 retry"
```

---

### Task 3: Data Dragon Ingestor (`es_MX` + `en_US`)

**Files:**
- Create: `pipeline/ingest_ddragon.py`
- Test: `tests/pipeline/test_ingest_ddragon.py`

**Interfaces:**
- Produces:
  - `fetch_latest_patch(client: httpx.Client) -> str` (returns full version e.g. `"16.1.1"`)
  - `fetch_static_data(client: httpx.Client, version: str, locale: str = "es_MX") -> dict[str, list[dict]]` returning keys: `champions`, `items`, `runes`, `summoner_spells`.
  - `write_static_data(conn: sqlite3.Connection, data: dict[str, list[dict]]) -> None`

- [ ] **Step 1: Write failing tests**

In `tests/pipeline/test_ingest_ddragon.py` (with `httpx.MockTransport` fixtures for `versions.json`, `champion.json`, `item.json`, `runesReforged.json`, `summoner.json`):
- `test_fetch_latest_patch_picks_first_entry()`
- `test_fetch_static_data_parses_champion_tags_and_damage_profile()`: confirms numeric `champ_id` (`int(key)`), Spanish `name`, `key_name`, `tags`, and inferred `damage_hint` (`"AP"` / `"AD"` / `"HYBRID"`).
- `test_write_static_data_populates_all_four_tables_idempotently()`: running `write_static_data` twice yields the exact same row counts with no duplicates.

- [ ] **Step 2: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_ingest_ddragon.py -v`
Expected: FAIL.

- [ ] **Step 3: Implement `pipeline/ingest_ddragon.py`**

Infer `damage_hint` cleanly from champion `info.attack` vs `info.magic` stats (no hardcoded champ lists). Flatten `runesReforged.json` trees into rows storing `(rune_id, tree_id, slot, name, icon_path)`.

- [ ] **Step 4: Run tests to verify pass**

Run: `py -m pytest tests/pipeline/test_ingest_ddragon.py -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add pipeline/ingest_ddragon.py tests/pipeline/test_ingest_ddragon.py
git commit -m "feat(pipeline): add localized data dragon ingestor"
```

---

### Task 4: Pro Data Ingestor (Leaguepedia Cargo API + Optional Oracle's Elixir CSV)

**Files:**
- Create: `pipeline/ingest_pro.py`
- Test: `tests/pipeline/test_ingest_pro.py`

**Interfaces:**
- Produces:
  - `fetch_leaguepedia_games(client: httpx.Client, leagues: list[str], since_date: str, page_size: int = 500) -> list[dict]` (handles `offset` pagination cleanly until `< page_size` returned; handles empty `cargoquery` gracefully).
  - `parse_oracles_elixir_csv(csv_path: Path, leagues: list[str], since_date: str) -> list[dict]` (optional manual enrichment producing the same normalized pro-game dict shape).
  - Normalized pro-game dict shape: `{"game_id": str, "patch": str, "league": str, "date": str, "winning_side": int, "blue_picks": list[str], "red_picks": list[str], "blue_bans": list[str], "red_bans": list[str]}` (picks ordered `[TOP, JUNGLE, MIDDLE, BOTTOM, UTILITY]`).

- [ ] **Step 1: Write failing tests**

In `tests/pipeline/test_ingest_pro.py`:
- `test_fetch_leaguepedia_paginates_until_empty()`: mock returns 2 pages (2 items, then 1 item with `page_size=2`); asserts 3 normalized games returned and patch strings normalized via `normalize_patch`.
- `test_fetch_leaguepedia_handles_empty_result()`: returns `[]` cleanly when `cargoquery` is absent or empty.
- `test_parse_oracles_elixir_csv_filters_league_and_date(tmp_path)`: writes a minimal 12-row CSV (10 players + 2 team rows) and verifies picks, roles, bans, winning side, and date/league filtering.

- [ ] **Step 2: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_ingest_pro.py -v`
Expected: FAIL.

- [ ] **Step 3: Implement `pipeline/ingest_pro.py`**

Query `https://lol.fandom.com/api.php` (`action=cargoquery`, `tables=ScoreboardGames`, `format=json`) with a clear descriptive `User-Agent` header. Skip malformed games cleanly without crashing the whole run.

- [ ] **Step 4: Run tests to verify pass**

Run: `py -m pytest tests/pipeline/test_ingest_pro.py -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add pipeline/ingest_pro.py tests/pipeline/test_ingest_pro.py
git commit -m "feat(pipeline): add leaguepedia cargo ingestor and optional oracle's elixir parser"
```

---

### Task 5: Incremental Match-V5 Sampler & Compact Feature Extractor

**Files:**
- Create: `pipeline/ingest_matches.py`
- Test: `tests/pipeline/test_ingest_matches.py`

**Interfaces:**
- Produces:
  - `extract_match_record(match_json: dict, timeline_json: dict | None, *, region: str, elo_tier: str, min_duration_sec: int = 300) -> dict | None` (returns `None` for remakes, duration `< min_duration_sec`, or non-SR queues outside `ALLOWED_SR_QUEUES`).
  - `sample_region_matches(client: RiotClient, region: str, elo_tiers: list[str], *, seen_match_ids: set[str], max_new_matches: int, min_duration_sec: int = 300) -> list[dict]` (catches `RiotRateLimitedError` mid-loop and returns all records gathered so far).

- [ ] **Step 1: Write failing tests**

In `tests/pipeline/test_ingest_matches.py`:
- `test_extract_match_record_skips_remake_and_aram()`
- `test_extract_match_record_skips_missing_team_position()`
- `test_extract_match_record_computes_cs10_gd10_gd14_and_deaths_pre10_from_timeline()`: uses a compact synthetic 15-minute timeline JSON verifying lane-opponent diff calculations and proximity-based `gank_death_pre10` classification.
- `test_extract_match_record_handles_missing_timeline_gracefully()`: sets `timeline_json=None`, keeps match/build/winrate fields, sets timeline-only metrics to `None`.
- `test_sample_region_matches_returns_partial_on_rate_limit()`: verifies partial progress is preserved instead of raising and losing the batch.

- [ ] **Step 2: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_ingest_matches.py -v`
Expected: FAIL.

- [ ] **Step 3: Implement `pipeline/ingest_matches.py`**

For `MASTER`/`GRANDMASTER`/`CHALLENGER`, fetch league entries from `/lol/league/v4/{tier}leagues/by-queue/RANKED_SOLO_5x5`; for lower Elo tiers (`EMERALD`, `PLATINUM`, `GOLD`, etc.), sample from `/lol/league/v4/entries/RANKED_SOLO_5x5/{tier}/{division}`. Resolve `puuid` from `summonerId` when absent (skipping deprecated fields cleanly), deduplicate against `seen_match_ids`, and extract compact per-participant records (including rune page IDs, summoner spells, item build order from `ITEM_PURCHASED` timeline events when available, and phase metrics).

- [ ] **Step 4: Run tests to verify pass**

Run: `py -m pytest tests/pipeline/test_ingest_matches.py -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add pipeline/ingest_matches.py tests/pipeline/test_ingest_matches.py
git commit -m "feat(pipeline): add incremental match-v5 sampler and timeline extractor"
```

---

### Task 6: Statistical Aggregator (`aggregate.py`)

**Files:**
- Create: `pipeline/aggregate.py`
- Test: `tests/pipeline/test_aggregate.py`

**Interfaces:**
- Produces:
  - `aggregate_soloq_records(records: list[dict]) -> dict[str, list[dict]]` returning tables: `champion_role_stats`, `matchup_stats`, `synergy_stats`, `recommended_builds`, `role_benchmarks`.
  - `aggregate_pro_games(games: list[dict], champ_name_to_id: dict[str, int]) -> dict[str, list[dict]]` returning `champion_role_stats`, `matchup_stats`, `synergy_stats` with `source="pro"`.
  - `write_aggregates(conn: sqlite3.Connection, tables: dict[str, list[dict]]) -> None`

- [ ] **Step 1: Write failing tests**

In `tests/pipeline/test_aggregate.py`:
- `test_aggregate_soloq_computes_matchups_synergies_and_benchmarks()`: feeds 4 synthetic match records across `KR` Master+ and `LA1` Gold; asserts exact win counts, matchup `avg_gd10`/`avg_csd10`, unordered pairwise synergy canonical ordering (`champ_a < champ_b` or role pair), and separate `role_benchmarks` rows for `KR/EUW1` `MASTER+` vs `LA1` `GOLD`.
- `test_aggregate_soloq_skips_null_timeline_metrics_in_averages()`: confirms matches without `cs10` do not drag averages down toward zero.
- `test_aggregate_pro_games_maps_champion_names_and_skips_unknowns()`
- `test_recommended_builds_groups_rune_pages_and_items_by_frequency()`

- [ ] **Step 2: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_aggregate.py -v`
Expected: FAIL.

- [ ] **Step 3: Implement `pipeline/aggregate.py`**

Compute p25/p50/p75 percentiles for `role_benchmarks` (CS@10, CS/m, GD@10/14, vision/m, KP%, deaths_pre10, obj_participation, dmg_share). Group `KR` + `EUW1` high-Elo under `region_group="GLOBAL_HIGH"` and `LA1` under `region_group="LA1"`.

- [ ] **Step 4: Run tests to verify pass**

Run: `py -m pytest tests/pipeline/test_aggregate.py -v`
Expected: PASS.

- [ ] **Step 5: Commit**

```powershell
git add pipeline/aggregate.py tests/pipeline/test_aggregate.py
git commit -m "feat(pipeline): add statistical aggregator for drafts, builds, and elo benchmarks"
```

---

### Task 7: Snapshot Builder Orchestrator & Public GitHub Actions Workflow

**Files:**
- Create: `pipeline/build_snapshot.py`
- Create: `.github/workflows/update-snapshot.yml`
- Test: `tests/pipeline/test_build_snapshot.py`

**Interfaces:**
- Produces:
  - `build_snapshot(out_dir: Path, *, config_path: Path, cache_path: Path | None = None, oracles_csv: Path | None = None, skip_riot: bool = False) -> dict` (writes `snapshot.db.zst` + `manifest.json` atomically; returns manifest dict with keys `schema_version`, `snapshot_version`, `patch`, `built_at`, `sha256`, `size_bytes`, `filename`, `sample_sizes`, `covered_regions`, `covered_elo_tiers`).
  - CLI entrypoint: `py -m pipeline.build_snapshot --out dist --cache cache/rolling_matches.jsonl`

- [ ] **Step 1: Write failing tests**

In `tests/pipeline/test_build_snapshot.py`:
- `test_build_snapshot_atomic_write_and_manifest_sha256(tmp_path)`: injects fixture static/pro/soloq data, runs `build_snapshot`, verifies `snapshot.db.zst` decompresses to a SQLite DB passing `verify_snapshot_db`, and asserts `manifest["sha256"]` matches the actual SHA-256 of `snapshot.db.zst`.
- `test_build_snapshot_leaves_existing_output_intact_on_failure(tmp_path)`: writes a sentinel `dist/snapshot.db.zst` + `manifest.json`, triggers an error mid-build, asserts existing files are untouched and no `.tmp` files remain.

- [ ] **Step 2: Run tests to verify failure**

Run: `py -m pytest tests/pipeline/test_build_snapshot.py -v`
Expected: FAIL.

- [ ] **Step 3: Implement `pipeline/build_snapshot.py` and `.github/workflows/update-snapshot.yml`**

Workflow details:
- Trigger: `schedule: cron '0 9 * * *'` (daily) + `workflow_dispatch`.
- Permissions: `contents: write` (to publish/update the `snapshot-latest` release on the **public** repo).
- Uses `actions/cache@v4` to persist `cache/rolling_matches.jsonl` (pruned to last 2 patches) so Match-V5 samples accumulate day over day.
- Reads `RIOT_API_KEY` from `${{ secrets.RIOT_API_KEY }}` (never printed or committed). Gracefully runs with `--skip-riot` if the secret is not yet configured so Data Dragon + Leaguepedia snapshots still publish!
- Runs `pytest tests/pipeline -q` before building and publishing.

- [ ] **Step 4: Run full test suite & verify smoke build**

Run: `py -m pytest tests/pipeline -v`
Expected: All tests PASS.

- [ ] **Step 5: Commit**

```powershell
git add pipeline/build_snapshot.py .github/workflows/update-snapshot.yml tests/pipeline/test_build_snapshot.py
git commit -m "feat(pipeline): add atomic snapshot builder and daily github actions workflow"
```

---

## Self-Review Check

- **Spec coverage:** Data Dragon localized (`es_MX`/`en_US`), Leaguepedia unattended daily pro ingest, optional Oracle's Elixir CSV loader, `KR`/`EUW1` Master+ global meta/builds, `LA1` Master+ & Elo-matched benchmarks, rolling cache for Personal Key limits, atomic SHA-256 verified `snapshot.db.zst` + `manifest.json`, public GitHub Actions workflow — all covered by Tasks 1–7.
- **Desktop/LCU/Draft/Post-Game/Gemini:** Intentionally separated into Plans 2–4 (per Scope Check rule) because each is its own testable subsystem and Plan 2 requires installing Rust (`rustup`) first.
- **Review Focus:** All 5 failure modes (`429`/backoff, remakes/missing timeline, Leaguepedia patch normalization/pagination, invalid roles/queues, atomic SHA-256 write) are pinned by explicit tests in Tasks 1, 2, 4, 5, 6, and 7.
- **No secret leaks:** `RIOT_API_KEY` comes exclusively from env/GitHub Secrets and is scrubbed from errors in `riot_client.py`.
