# LoL AI Coach — Phase 3: Draft Engine, Flex/Clash Optimizer, Dynamic Builds & Gemini Coach Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement the deterministic Empirical-Bayes draft recommendation engine, Flex/Clash premade team swap optimizer, situational dynamic build/rune engine (wired to 1-click `LoLCoach` import), and on-demand Spanish Gemini explanation layer inside `apps/desktop/src-tauri` + `DraftView.tsx`.

**Architecture:** Pure Rust domain modules (`draft_engine.rs`, `team_optimizer.rs`, `build_engine.rs`, `gemini_client.rs`) reading read-only `snapshot.db` + local `user.db` (`champion_mastery_cache`, `friends_roster`, `matches`). All scores return full numeric breakdowns + sample-size confidence (`high`/`medium`/`low`). Gemini receives **only** compact structured JSON and gracefully degrades if no key is configured.

**Tech Stack:** Rust (`rusqlite`, `reqwest`, `serde`, `thiserror`), React 19 + TypeScript + Vite.

**Spec:** [2026-12-31-lol-ai-coach-design.md](../specs/2026-12-31-lol-ai-coach-design.md)

## Global Constraints
- Zero hallucinated stats: Gemini prompt forbids inventing winrates, counters, items, or timestamps absent from input JSON.
- Empirical-Bayes smoothing (`m` pseudo-count constants configurable) prevents low-sample flukes (`1-0`) from outranking proven picks.
- Supports both live LCU champ select and **Manual Draft Simulator** when the client is closed.
- Ranked anonymity preserved: Flex/Clash optimizer activates **only** for `premade_riot_id` slots matched in `friends_roster`.

## Core Modules & Tasks
1. **`draft_engine.rs`**: Empirical-Bayes `counter_score`, `synergy_score`, `meta_score` (blended `GLOBAL_HIGH` + `PRO` time-decayed), `personal_skill_score` (log mastery + recency + queue-weighted personal WR), comp balance heuristics (AD/AP mix, engage/frontline, waveclear/peel), ranked candidate list with `confidence` & source badges (`Pro`, `High-Elo`, `Personal`).
2. **`team_optimizer.rs`**: When ≥2 roster friends share a lobby (Flex/Clash), evaluates valid role-to-champion assignments for unpicked friend slots and surfaces top 3 team pick/swap plans.
3. **`build_engine.rs`**: Selects best `recommended_builds` row (matchup-specific when sample threshold met, else general role row) from `GLOBAL_HIGH` (`KR`/`EUW1` Master+) + enemy-comp situational modifiers (heavy AP/AD, healing/anti-heal, tanks/`% pen`, heavy CC/tenacity).
4. **`gemini_client.rs`**: Calls Gemini REST API (`gemini-2.5-flash` default, configurable) with compact JSON only, scrubbing key from errors, Spanish system prompt invariants, graceful fallback when key missing/quota hit.
5. **`DraftView.tsx` upgrade**: Live LCU or Manual Draft Simulator toggle, top ranked pick cards with factor breakdown bars, confidence badges, Flex/Clash team plan strip, dynamic build + 1-click **"Importar runas a LoLCoach"**, and on-demand **"Explicar con IA"** button.
