"""Statistical aggregator producing snapshot.db rows from SoloQ and Pro records."""

from __future__ import annotations

import json
import sqlite3
from collections import defaultdict
from itertools import combinations
from typing import Any

_ORDERED_ROLES: tuple[str, ...] = ("TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY")
_BENCHMARK_METRICS: tuple[str, ...] = (
    "cs10",
    "cs_per_min",
    "gd10",
    "gd14",
    "vision_per_min",
    "kp",
    "deaths_pre10",
    "gank_deaths_pre10",
    "obj_participations",
    "dmg_share",
)


def _region_group(region: str, elo_tier: str) -> str:
    upper = region.upper()
    if upper in ("KR", "EUW1", "NA1") and elo_tier.upper() == "MASTER+":
        return "GLOBAL_HIGH"
    return upper


def _percentile(sorted_vals: list[float], p: float) -> float:
    if len(sorted_vals) == 1:
        return round(sorted_vals[0], 4)
    idx = (len(sorted_vals) - 1) * p
    low = int(idx)
    high = min(low + 1, len(sorted_vals) - 1)
    frac = idx - low
    return round(sorted_vals[low] + (sorted_vals[high] - sorted_vals[low]) * frac, 4)


def _canonical_pair(
    a_id: int, a_role: str, b_id: int, b_role: str
) -> tuple[int, str, int, str]:
    if (a_id, a_role) <= (b_id, b_role):
        return a_id, a_role, b_id, b_role
    return b_id, b_role, a_id, a_role


def _avg(values: list[float]) -> float | None:
    if not values:
        return None
    return round(sum(values) / len(values), 2)


def _top_variants_json(variants: dict[str, list[int]], *, limit: int = 3) -> str:
    ranked = sorted(variants.items(), key=lambda kv: (-kv[1][0], -kv[1][1]))[:limit]
    rows = []
    for key, (games, wins) in ranked:
        parsed = json.loads(key)
        rows.append({**parsed, "games": games, "wins": wins})
    return json.dumps(rows, ensure_ascii=False)


def _record_variant(variants: dict[str, list[int]], sig: str, win: int) -> None:
    entry = variants.get(sig)
    if entry is None:
        variants[sig] = [1, win]
    else:
        entry[0] += 1
        entry[1] += win


_MIN_COMPLETED_ITEM_GOLD = 900


def _filter_completed_items(
    items: list[int], item_gold: dict[int, int] | None
) -> list[int]:
    if not item_gold:
        return items
    completed = [int(i) for i in items if item_gold.get(int(i), 0) >= _MIN_COMPLETED_ITEM_GOLD]
    return completed


def aggregate_soloq_records(
    records: list[dict[str, Any]],
    *,
    item_gold: dict[int, int] | None = None,
) -> dict[str, list[dict[str, Any]]]:
    """Aggregate extracted Match-V5 records into snapshot table rows."""
    champ_stats: dict[tuple[str, str, str, str, int], dict[str, int]] = defaultdict(
        lambda: {"games": 0, "wins": 0, "picks": 0, "bans": 0}
    )
    matchups: dict[tuple[str, str, int, str, int, str], dict[str, Any]] = defaultdict(
        lambda: {"games": 0, "wins": 0, "gd10": [], "csd10": []}
    )
    synergies: dict[tuple[str, str, int, str, int, str], dict[str, int]] = defaultdict(
        lambda: {"games": 0, "wins": 0}
    )
    builds: dict[tuple[str, str, int, str, int], dict[str, Any]] = defaultdict(
        lambda: {
            "games": 0,
            "wins": 0,
            "runes": {},
            "spells": {},
            "core": {},
            "situational": {},
        }
    )
    benchmarks: dict[tuple[str, str, str, str, int, str], list[float]] = defaultdict(list)
    skill_orders: dict[tuple[str, str, int, str, str], list[int]] = {}

    for rec in records:
        patch = str(rec["patch"])
        rgroup = _region_group(str(rec["region"]), str(rec["elo_tier"]))
        elo_tier = str(rec["elo_tier"]).upper()
        parts = rec.get("participants") or []

        for cid in rec.get("bans") or []:
            key = (patch, rgroup, "ALL", elo_tier, int(cid))
            champ_stats[key]["bans"] += 1

        by_team_role: dict[tuple[int, str], dict[str, Any]] = {}
        by_team: dict[int, list[dict[str, Any]]] = defaultdict(list)
        for p in parts:
            cid = int(p["champ_id"])
            role = str(p["role"])
            win = 1 if p["win"] else 0
            tid = int(p["team_id"])
            by_team_role[(tid, role)] = p
            by_team[tid].append(p)

            cs_entry = champ_stats[(patch, rgroup, role, elo_tier, cid)]
            cs_entry["games"] += 1
            cs_entry["wins"] += win
            cs_entry["picks"] += 1

            for metric in _BENCHMARK_METRICS:
                val = p.get(metric)
                if val is None:
                    continue
                fval = float(val)
                benchmarks[(patch, rgroup, role, elo_tier, 0, metric)].append(fval)
                benchmarks[(patch, rgroup, role, elo_tier, cid, metric)].append(fval)

        for p in parts:
            cid = int(p["champ_id"])
            role = str(p["role"])
            win = 1 if p["win"] else 0
            enemy_tid = 200 if int(p["team_id"]) == 100 else 100
            opp = by_team_role.get((enemy_tid, role))
            opp_cid = int(opp["champ_id"]) if opp is not None else 0

            if opp is not None:
                m_entry = matchups[(patch, rgroup, cid, role, opp_cid, role)]
                m_entry["games"] += 1
                m_entry["wins"] += win
                if p.get("gd10") is not None:
                    m_entry["gd10"].append(float(p["gd10"]))
                if p.get("csd10") is not None:
                    m_entry["csd10"].append(float(p["csd10"]))

            # Build aggregation: global (enemy_champ_id=0) + matchup-specific when enemy exists.
            targets = [(patch, rgroup, cid, role, 0)]
            if opp_cid > 0:
                targets.append((patch, rgroup, cid, role, opp_cid))
            rune_sig = json.dumps({"runes": p.get("runes") or {}}, sort_keys=True)
            spell_sig = json.dumps({"spells": p.get("spells") or []}, sort_keys=True)
            purchase_order = p.get("purchase_order") or []
            raw_source = purchase_order or p.get("final_items") or []
            core_source = _filter_completed_items(raw_source, item_gold)
            core_sig = json.dumps({"items": core_source[:3]}, sort_keys=True)
            sit_source = core_source[3:6] if len(core_source) > 3 else []
            sit_sig = json.dumps({"items": sit_source}, sort_keys=True) if sit_source else None

            for bkey in targets:
                b_entry = builds[bkey]
                b_entry["games"] += 1
                b_entry["wins"] += win
                _record_variant(b_entry["runes"], rune_sig, win)
                _record_variant(b_entry["spells"], spell_sig, win)
                if core_source:
                    _record_variant(b_entry["core"], core_sig, win)
                if sit_sig:
                    _record_variant(b_entry["situational"], sit_sig, win)

            so = p.get("skill_order")
            if isinstance(so, str) and so:
                _record_variant(skill_orders, f"{patch}|{rgroup}|{cid}|{role}|{so}", win)

        for team_parts in by_team.values():
            for pa, pb in combinations(team_parts, 2):
                ca, ra, cb, rb = _canonical_pair(
                    int(pa["champ_id"]), str(pa["role"]), int(pb["champ_id"]), str(pb["role"])
                )
                s_entry = synergies[(patch, rgroup, ca, ra, cb, rb)]
                s_entry["games"] += 1
                s_entry["wins"] += 1 if pa["win"] else 0

    return {
        "champion_role_stats": [
            {
                "patch": k[0],
                "region_group": k[1],
                "role": k[2],
                "elo_tier": k[3],
                "champ_id": k[4],
                "source": "soloq",
                **v,
            }
            for k, v in champ_stats.items()
        ],
        "matchup_stats": [
            {
                "patch": k[0],
                "region_group": k[1],
                "champ_id": k[2],
                "role": k[3],
                "enemy_champ_id": k[4],
                "enemy_role": k[5],
                "source": "soloq",
                "games": v["games"],
                "wins": v["wins"],
                "avg_gd10": _avg(v["gd10"]),
                "avg_csd10": _avg(v["csd10"]),
            }
            for k, v in matchups.items()
        ],
        "synergy_stats": [
            {
                "patch": k[0],
                "region_group": k[1],
                "champ_a": k[2],
                "role_a": k[3],
                "champ_b": k[4],
                "role_b": k[5],
                "source": "soloq",
                **v,
            }
            for k, v in synergies.items()
        ],
        "recommended_builds": [
            {
                "patch": k[0],
                "region_group": k[1],
                "champ_id": k[2],
                "role": k[3],
                "enemy_champ_id": k[4],
                "rune_pages_json": _top_variants_json(v["runes"], limit=5),
                "spells_json": _top_variants_json(v["spells"], limit=3),
                "core_items_json": _top_variants_json(v["core"], limit=5),
                "situational_items_json": _top_variants_json(v["situational"], limit=5),
                "games": v["games"],
                "wins": v["wins"],
            }
            for k, v in builds.items()
        ],
        "role_benchmarks": [
            {
                "patch": k[0],
                "region_group": k[1],
                "role": k[2],
                "elo_tier": k[3],
                "champ_id": k[4],
                "metric": k[5],
                "samples": len(vals),
                "p25": _percentile(sorted_vals, 0.25),
                "p50": _percentile(sorted_vals, 0.50),
                "p75": _percentile(sorted_vals, 0.75),
            }
            for k, vals in benchmarks.items()
            if vals and (sorted_vals := sorted(vals))
        ],
        "champion_skill_orders": [
            {
                "patch": parts[0],
                "region_group": parts[1],
                "champ_id": int(parts[2]),
                "role": parts[3],
                "skill_order": parts[4],
                "games": gw[0],
                "wins": gw[1],
            }
            for raw_k, gw in skill_orders.items()
            if len(parts := raw_k.split("|", 4)) == 5
        ],
    }


def aggregate_pro_games(
    games: list[dict[str, Any]], champ_name_to_id: dict[str, int]
) -> dict[str, list[dict[str, Any]]]:
    """Aggregate normalized pro games into snapshot rows tagged with source='pro'."""
    lookup = {k.lower().strip(): int(v) for k, v in champ_name_to_id.items()}
    champ_stats: dict[tuple[str, str, int], dict[str, int]] = defaultdict(
        lambda: {"games": 0, "wins": 0, "picks": 0, "bans": 0}
    )
    matchups: dict[tuple[str, int, str, int, str], dict[str, int]] = defaultdict(
        lambda: {"games": 0, "wins": 0}
    )
    synergies: dict[tuple[str, int, str, int, str], dict[str, int]] = defaultdict(
        lambda: {"games": 0, "wins": 0}
    )

    for game in games:
        patch = str(game["patch"])
        winner = int(game["winning_side"])

        for ban_name in (game.get("blue_bans") or []) + (game.get("red_bans") or []):
            cid = lookup.get(str(ban_name).lower().strip())
            if cid is not None:
                champ_stats[(patch, "ALL", cid)]["bans"] += 1

        blue_mapped: list[tuple[int, str] | None] = []
        red_mapped: list[tuple[int, str] | None] = []
        for idx, role in enumerate(_ORDERED_ROLES):
            bname = (game.get("blue_picks") or [])[idx] if idx < len(game.get("blue_picks") or []) else ""
            rname = (game.get("red_picks") or [])[idx] if idx < len(game.get("red_picks") or []) else ""
            bcid = lookup.get(str(bname).lower().strip())
            rcid = lookup.get(str(rname).lower().strip())
            blue_mapped.append((bcid, role) if bcid is not None else None)
            red_mapped.append((rcid, role) if rcid is not None else None)

        for side_idx, side_mapped in ((1, blue_mapped), (2, red_mapped)):
            win = 1 if winner == side_idx else 0
            valid = [entry for entry in side_mapped if entry is not None]
            for cid, role in valid:
                cs = champ_stats[(patch, role, cid)]
                cs["games"] += 1
                cs["wins"] += win
                cs["picks"] += 1
            for (ca, ra), (cb, rb) in combinations(valid, 2):
                pa, pra, pb, prb = _canonical_pair(ca, ra, cb, rb)
                sy = synergies[(patch, pa, pra, pb, prb)]
                sy["games"] += 1
                sy["wins"] += win

        for b_entry, r_entry in zip(blue_mapped, red_mapped):
            if b_entry is None or r_entry is None:
                continue
            bcid, role = b_entry
            rcid, _ = r_entry
            mb = matchups[(patch, bcid, role, rcid, role)]
            mb["games"] += 1
            mb["wins"] += 1 if winner == 1 else 0
            mr = matchups[(patch, rcid, role, bcid, role)]
            mr["games"] += 1
            mr["wins"] += 1 if winner == 2 else 0

    return {
        "champion_role_stats": [
            {
                "patch": k[0],
                "region_group": "PRO",
                "role": k[1],
                "elo_tier": "PRO",
                "champ_id": k[2],
                "source": "pro",
                **v,
            }
            for k, v in champ_stats.items()
        ],
        "matchup_stats": [
            {
                "patch": k[0],
                "region_group": "PRO",
                "champ_id": k[1],
                "role": k[2],
                "enemy_champ_id": k[3],
                "enemy_role": k[4],
                "source": "pro",
                "games": v["games"],
                "wins": v["wins"],
                "avg_gd10": None,
                "avg_csd10": None,
            }
            for k, v in matchups.items()
        ],
        "synergy_stats": [
            {
                "patch": k[0],
                "region_group": "PRO",
                "champ_a": k[1],
                "role_a": k[2],
                "champ_b": k[3],
                "role_b": k[4],
                "source": "pro",
                **v,
            }
            for k, v in synergies.items()
        ],
    }


def write_aggregates(
    conn: sqlite3.Connection, tables: dict[str, list[dict[str, Any]]]
) -> None:
    """Persist aggregated rows idempotently into snapshot.db."""
    if rows := tables.get("champion_role_stats"):
        conn.executemany(
            """
            INSERT OR REPLACE INTO champion_role_stats (
                patch, region_group, role, elo_tier, champ_id, source,
                games, wins, picks, bans
            ) VALUES (
                :patch, :region_group, :role, :elo_tier, :champ_id, :source,
                :games, :wins, :picks, :bans
            )
            """,
            rows,
        )
    if rows := tables.get("matchup_stats"):
        conn.executemany(
            """
            INSERT OR REPLACE INTO matchup_stats (
                patch, region_group, champ_id, role, enemy_champ_id, enemy_role,
                source, games, wins, avg_gd10, avg_csd10
            ) VALUES (
                :patch, :region_group, :champ_id, :role, :enemy_champ_id, :enemy_role,
                :source, :games, :wins, :avg_gd10, :avg_csd10
            )
            """,
            rows,
        )
    if rows := tables.get("synergy_stats"):
        conn.executemany(
            """
            INSERT OR REPLACE INTO synergy_stats (
                patch, region_group, champ_a, role_a, champ_b, role_b,
                source, games, wins
            ) VALUES (
                :patch, :region_group, :champ_a, :role_a, :champ_b, :role_b,
                :source, :games, :wins
            )
            """,
            rows,
        )
    if rows := tables.get("recommended_builds"):
        conn.executemany(
            """
            INSERT OR REPLACE INTO recommended_builds (
                patch, region_group, champ_id, role, enemy_champ_id,
                rune_pages_json, spells_json, core_items_json,
                situational_items_json, games, wins
            ) VALUES (
                :patch, :region_group, :champ_id, :role, :enemy_champ_id,
                :rune_pages_json, :spells_json, :core_items_json,
                :situational_items_json, :games, :wins
            )
            """,
            rows,
        )
    if rows := tables.get("role_benchmarks"):
        conn.executemany(
            """
            INSERT OR REPLACE INTO role_benchmarks (
                patch, region_group, role, elo_tier, champ_id, metric,
                samples, p25, p50, p75
            ) VALUES (
                :patch, :region_group, :role, :elo_tier, :champ_id, :metric,
                :samples, :p25, :p50, :p75
            )
            """,
            rows,
        )
    if rows := tables.get("champion_skill_orders"):
        conn.executemany(
            """
            INSERT OR REPLACE INTO champion_skill_orders (
                patch, region_group, champ_id, role, skill_order, games, wins
            ) VALUES (
                :patch, :region_group, :champ_id, :role, :skill_order, :games, :wins
            )
            """,
            rows,
        )
