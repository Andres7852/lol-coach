# LoL AI Coach — Phase 4: Post-Game Macro Analyzer, Dual Benchmarks, AI Coach & Release Packaging Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver automatic post-game phase-by-phase macro analysis (`Match-V5` + `Timeline`) benchmarked against both **`LA1` same-Elo** and **`KR`/`EUW1` Master+**, cached Spanish Gemini coaching reports, historical trend view, and Windows `.exe` installer packaging + release updater check.

**Architecture:** Pure Rust `postgame.rs` module extracts Early/Laning (`0–14m`), Mid (`14–25m`), Late (`25m+`), Vision, Deaths (gank pre-10m excluding bot 2v2 partner, high-cost objective deaths within 60s before Dragon/Herald/Baron), and itemization checks. Reports persist in `post_game_reports` in `user.db` so Gemini is never re-called when reopening a match.

**Tech Stack:** Rust (`rusqlite`, `serde`, `thiserror`), Tauri v2 NSIS bundler, React 19 + TypeScript.

**Spec:** [2026-12-31-lol-ai-coach-design.md](../specs/2026-12-31-lol-ai-coach-design.md)

## Global Constraints
- Auto-fetch triggered when LCU transitions to `EndOfGame`/`WaitingForStats` with backoff until `Match-V5` + `Timeline` are ready.
- Zero live mid-game tactical alerts or cooldown timers (strictly post-game reflection).
- Missing/invalid timeline (remakes, unsupported queues) shows clear notice without crashing.

## Core Modules & Tasks
1. **`postgame.rs`**: Phase metrics extractor (`cs10`, `cs_per_min`, `gd10`, `gd14`, `xp_diff_10`, `solo_kills`, `gank_deaths_pre10`, `kp`, `obj_participation`, `isolated_deaths`, `high_cost_deaths`, `vision_per_min`, `control_wards`, `dmg_share`) + dual benchmark lookup (`LA1` same-Elo vs `GLOBAL_HIGH` `MASTER+` + personal avg) returning top 3 strengths & top 3 priority leaks with exact timestamps.
2. **Auto End-of-Game watcher & lazy timeline loader**: Hooks LCU gameflow polling -> triggers `ensure_match_timeline` + `analyze_match` on match end.
3. **Post-game Gemini report caching**: Generates phase-by-phase Spanish summary + 1 concrete focus goal for next match; persisted in `post_game_reports.llm_coaching_md`.
4. **`PostGameView.tsx` & `TrendsView.tsx`**: Interactive match drill-down from `HomeView`, benchmark toggle (`Mi Elo LAN` / `KR-EUW Master+` / `Mi promedio`), exact timestamped death/objective timeline, AI coaching panel, and trend metrics across cached games.
5. **Windows `.exe` packaging & friend guide**: `pnpm tauri build` (NSIS installer), update check against public GitHub Releases, and Spanish `README.md` with step-by-step friend setup (including how to get a free Riot Personal API Key).
