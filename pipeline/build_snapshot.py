"""Orchestrator that builds an atomic, SHA-256-verified snapshot.db.zst + manifest.json."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sqlite3
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

import httpx
import yaml
import zstandard as zstd

from pipeline.aggregate import aggregate_pro_games, aggregate_soloq_records, write_aggregates
from pipeline.ingest_ddragon import (
    fetch_english_champion_names,
    fetch_latest_patch,
    fetch_static_data,
    write_static_data,
)
from pipeline.ingest_matches import sample_region_matches
from pipeline.ingest_pro import fetch_leaguepedia_games, parse_oracles_elixir_csv
from pipeline.normalize import normalize_patch
from pipeline.riot_client import RiotClient
from pipeline.schema import SCHEMA_VERSION, init_snapshot_db, verify_snapshot_db

_HIGH_ELO_TIERS = ["CHALLENGER", "GRANDMASTER", "MASTER"]


def _load_config(config_path: Path) -> dict[str, Any]:
    with config_path.open("r", encoding="utf-8") as fh:
        return yaml.safe_load(fh) or {}


def _load_rolling_cache(cache_path: Path | None) -> list[dict[str, Any]]:
    if cache_path is None or not cache_path.is_file():
        return []
    records: list[dict[str, Any]] = []
    with cache_path.open("r", encoding="utf-8") as fh:
        for line in fh:
            line = line.strip()
            if not line:
                continue
            try:
                records.append(json.loads(line))
            except json.JSONDecodeError:
                continue
    return records


def _patch_sort_key(patch: str) -> tuple[int, int, int, str]:
    parts = patch.strip().split(".", 1)
    try:
        major = int(parts[0])
    except (ValueError, IndexError):
        return (0, 0, 0, patch)
    if len(parts) < 2:
        return (major, 0, 0, patch)
    minor_part = parts[1]
    if minor_part.isdigit():
        return (major, 1, int(minor_part), patch)
    match = re.match(r"^S(\d+)$", minor_part, re.IGNORECASE)
    if match:
        return (major, 0, int(match.group(1)), patch)
    return (major, 0, 0, patch)


def _save_rolling_cache(
    cache_path: Path, records: list[dict[str, Any]], *, keep_patches: int
) -> list[dict[str, Any]]:
    patches = sorted(
        {str(r["patch"]) for r in records if r.get("patch")},
        key=_patch_sort_key,
    )
    keep = set(patches[-keep_patches:]) if keep_patches > 0 else set(patches)
    pruned = [r for r in records if str(r.get("patch")) in keep]
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = cache_path.with_suffix(".tmp")
    with tmp_path.open("w", encoding="utf-8") as fh:
        for rec in pruned:
            fh.write(json.dumps(rec, separators=(",", ":")) + "\n")
    os.replace(tmp_path, cache_path)
    return pruned


def _build_champ_name_map(
    champions: list[dict[str, Any]],
    *,
    english_names: dict[int, str] | None = None,
) -> dict[str, int]:
    mapping: dict[str, int] = {}
    en_lookup = english_names or {}
    for ch in champions:
        cid = int(ch["champ_id"])
        aliases = [str(ch["name"]), str(ch["key_name"])]
        if cid in en_lookup:
            aliases.append(en_lookup[cid])
        for alias in aliases:
            cleaned = alias.lower().strip()
            if not cleaned:
                continue
            mapping[cleaned] = cid
            compact = re.sub(r"[^a-z0-9]", "", cleaned)
            if compact:
                mapping[compact] = cid
    return mapping


def _safe_unlink(path: Path) -> None:
    try:
        path.unlink(missing_ok=True)
    except OSError:
        pass


def build_snapshot(
    out_dir: Path,
    *,
    config_path: Path,
    cache_path: Path | None = None,
    oracles_csv: Path | None = None,
    skip_riot: bool = False,
    patch_override: str | None = None,
    static_data_override: dict[str, list[dict[str, Any]]] | None = None,
    pro_games_override: list[dict[str, Any]] | None = None,
    soloq_records_override: list[dict[str, Any]] | None = None,
    _fail_before_swap: bool = False,
) -> dict[str, Any]:
    """Build and atomically publish snapshot.db.zst and manifest.json inside out_dir."""
    cfg = _load_config(config_path)
    locale = str(cfg.get("primary_locale", "es_MX"))
    global_regions = list(cfg.get("global_high_elo_regions", ["KR", "EUW1"]))
    local_region = str(cfg.get("local_region", "LA1"))
    local_tiers = list(cfg.get("local_benchmark_tiers", ["EMERALD", "PLATINUM", "GOLD"]))
    pro_leagues = list(cfg.get("pro_leagues", ["LCK", "LPL", "LEC"]))
    pro_lookback_days = int(cfg.get("pro_lookback_days", 30))
    max_matches = int(cfg.get("max_matches_per_region_run", 150))
    min_duration = int(cfg.get("min_game_duration_sec", 300))
    keep_patches = int(cfg.get("rolling_patches_to_keep", 2))

    with httpx.Client(timeout=20.0) as http:
        full_patch = patch_override or fetch_latest_patch(http)
        patch = normalize_patch(full_patch) or full_patch
        static_data = static_data_override or fetch_static_data(http, full_patch, locale=locale)
        english_names: dict[int, str] = {}
        if static_data_override is None and locale.lower() != "en_us":
            try:
                english_names = fetch_english_champion_names(http, full_patch)
            except httpx.HTTPError as exc:
                print(
                    f"::warning::Failed to fetch en_US champion aliases: {exc}",
                    file=sys.stderr,
                )

        since_date = (datetime.now(timezone.utc) - timedelta(days=pro_lookback_days)).strftime(
            "%Y-%m-%d"
        )
        if pro_games_override is not None:
            pro_games = pro_games_override
        else:
            try:
                pro_games = fetch_leaguepedia_games(http, pro_leagues, since_date)
            except httpx.HTTPError as exc:
                print(
                    f"::warning::Leaguepedia fetch failed, continuing without live pro games: {exc}",
                    file=sys.stderr,
                )
                pro_games = []
            if oracles_csv is not None and oracles_csv.is_file():
                existing_ids = {g["game_id"] for g in pro_games}
                for extra in parse_oracles_elixir_csv(oracles_csv, pro_leagues, since_date):
                    if extra["game_id"] not in existing_ids:
                        pro_games.append(extra)

    if soloq_records_override is not None:
        soloq_records = list(soloq_records_override)
    else:
        soloq_records = _load_rolling_cache(cache_path)
        riot_key = os.environ.get("RIOT_API_KEY", "").strip()
        if not skip_riot and riot_key:
            seen_ids = {str(r["match_id"]) for r in soloq_records if r.get("match_id")}
            jobs: list[tuple[str, list[str], int]] = [
                (region, _HIGH_ELO_TIERS, max_matches) for region in global_regions
            ]
            jobs.append((local_region, _HIGH_ELO_TIERS, max_matches))
            if local_tiers:
                jobs.append((local_region, local_tiers, max_matches))
            with RiotClient(riot_key) as rclient:
                for region, tiers, quota in jobs:
                    try:
                        batch = sample_region_matches(
                            rclient,
                            region,
                            tiers,
                            seen_match_ids=seen_ids,
                            max_new_matches=quota,
                            min_duration_sec=min_duration,
                        )
                    except Exception:
                        if cache_path is not None and soloq_records:
                            _save_rolling_cache(
                                cache_path, soloq_records, keep_patches=keep_patches
                            )
                        raise
                    if batch:
                        seen_ids.update(str(r["match_id"]) for r in batch)
                        soloq_records.extend(batch)
                        if cache_path is not None:
                            soloq_records = _save_rolling_cache(
                                cache_path, soloq_records, keep_patches=keep_patches
                            )

    out_dir.mkdir(parents=True, exist_ok=True)
    tmp_db = out_dir / "snapshot.db.tmp"
    tmp_zst = out_dir / "snapshot.db.zst.tmp"
    tmp_manifest = out_dir / "manifest.json.tmp"
    final_zst = out_dir / "snapshot.db.zst"
    final_manifest = out_dir / "manifest.json"

    try:
        _safe_unlink(tmp_db)
        conn = sqlite3.connect(tmp_db)
        try:
            init_snapshot_db(conn)
            write_static_data(conn, static_data)
            item_gold = {
                int(it["item_id"]): int(it.get("total_gold", 0))
                for it in static_data.get("items", [])
                if "item_id" in it
            }
            soloq_tables = aggregate_soloq_records(soloq_records, item_gold=item_gold or None)
            write_aggregates(conn, soloq_tables)
            pro_tables = aggregate_pro_games(
                pro_games,
                _build_champ_name_map(
                    static_data.get("champions", []),
                    english_names=english_names,
                ),
            )
            write_aggregates(conn, pro_tables)

            built_at = datetime.now(timezone.utc).isoformat()
            snapshot_version = f"{patch}-{datetime.now(timezone.utc).strftime('%Y%m%d%H%M%S')}"
            covered_regions = sorted(set(global_regions + [local_region]))
            covered_tiers = ["MASTER+"] + [t.upper() for t in local_tiers]
            sample_sizes = {
                "soloq_matches": len(soloq_records),
                "pro_games": len(pro_games),
                "champions": len(static_data.get("champions", [])),
            }
            meta_rows = [
                ("snapshot_version", snapshot_version),
                ("patch", patch),
                ("full_patch", full_patch),
                ("built_at", built_at),
                ("covered_regions", json.dumps(covered_regions)),
                ("covered_elo_tiers", json.dumps(covered_tiers)),
                ("sample_sizes", json.dumps(sample_sizes)),
            ]
            conn.executemany(
                "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)", meta_rows
            )
            conn.commit()
        finally:
            conn.close()

        if not verify_snapshot_db(tmp_db):
            raise RuntimeError("Generated snapshot.db failed integrity check")

        cctx = zstd.ZstdCompressor(level=10)
        compressed = cctx.compress(tmp_db.read_bytes())
        tmp_zst.write_bytes(compressed)
        sha256 = hashlib.sha256(compressed).hexdigest()

        manifest: dict[str, Any] = {
            "schema_version": SCHEMA_VERSION,
            "snapshot_version": snapshot_version,
            "patch": patch,
            "full_patch": full_patch,
            "built_at": built_at,
            "filename": "snapshot.db.zst",
            "size_bytes": len(compressed),
            "sha256": sha256,
            "sample_sizes": sample_sizes,
            "covered_regions": covered_regions,
            "covered_elo_tiers": covered_tiers,
        }
        tmp_manifest.write_text(json.dumps(manifest, indent=2), encoding="utf-8")

        if _fail_before_swap:
            raise RuntimeError("boom")

        os.replace(tmp_zst, final_zst)
        os.replace(tmp_manifest, final_manifest)
        return manifest
    finally:
        _safe_unlink(tmp_db)
        _safe_unlink(tmp_zst)
        _safe_unlink(tmp_manifest)


def main() -> None:
    parser = argparse.ArgumentParser(description="Build LoL AI Coach snapshot artifact.")
    parser.add_argument("--config", type=Path, default=Path("pipeline/config.yaml"))
    parser.add_argument("--out", type=Path, default=Path("dist"))
    parser.add_argument("--cache", type=Path, default=Path("cache/rolling_matches.jsonl"))
    parser.add_argument("--oracles-csv", type=Path, default=None)
    parser.add_argument("--skip-riot", action="store_true")
    args = parser.parse_args()

    manifest = build_snapshot(
        args.out,
        config_path=args.config,
        cache_path=args.cache,
        oracles_csv=args.oracles_csv,
        skip_riot=args.skip_riot,
    )
    print(json.dumps(manifest, indent=2))


if __name__ == "__main__":
    main()
