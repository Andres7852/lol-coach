"""Incremental Riot Match-V5 sampler and compact timeline feature extractor."""

from __future__ import annotations

from collections import defaultdict
from typing import Any

from pipeline.normalize import (
    ALLOWED_SR_QUEUES,
    normalize_patch,
    normalize_role,
    platform_to_routing,
)
from pipeline.riot_client import (
    RiotAuthError,
    RiotClient,
    RiotClientError,
    RiotRateLimitedError,
)

_HIGH_ELO_TIERS: frozenset[str] = frozenset({"CHALLENGER", "GRANDMASTER", "MASTER"})
_MAJOR_MONSTERS: frozenset[str] = frozenset(
    {"DRAGON", "RIFTHERALD", "HORDE", "BARON_NASHOR", "ATAKHAN"}
)


def _extract_rune_signature(perks: dict[str, Any]) -> dict[str, Any]:
    styles = perks.get("styles") or []
    primary = styles[0] if len(styles) > 0 else {}
    secondary = styles[1] if len(styles) > 1 else {}
    stat_perks = perks.get("statPerks") or {}
    return {
        "primary_style": int(primary.get("style", 0)),
        "primary_perks": [int(s.get("perk", 0)) for s in primary.get("selections") or []],
        "secondary_style": int(secondary.get("style", 0)),
        "secondary_perks": [int(s.get("perk", 0)) for s in secondary.get("selections") or []],
        "stat_perks": [
            int(stat_perks.get("offense", 0)),
            int(stat_perks.get("flex", 0)),
            int(stat_perks.get("defense", 0)),
        ],
    }


def _participant_frame_cs(pframe: dict[str, Any]) -> int:
    return int(pframe.get("minionsKilled", 0)) + int(pframe.get("jungleMinionsKilled", 0))


def _extract_timeline_features(
    timeline_json: dict[str, Any],
    participants_by_id: dict[int, dict[str, Any]],
) -> dict[int, dict[str, Any]]:
    frames = timeline_json.get("info", {}).get("frames") or []
    out: dict[int, dict[str, Any]] = {
        pid: {
            "cs10": None,
            "gd10": None,
            "csd10": None,
            "gd14": None,
            "deaths_pre10": 0,
            "gank_deaths_pre10": 0,
            "obj_participations": 0,
            "purchase_order": [],
            "skill_levels": [],
        }
        for pid in participants_by_id
    }
    if not frames:
        for pid in out:
            out[pid]["deaths_pre10"] = None
            out[pid]["gank_deaths_pre10"] = None
            out[pid]["obj_participations"] = None
        return out

    # Map each participant to their enemy lane opponent(s) by normalized role.
    # For bot-lane roles (BOTTOM/UTILITY), both enemy ADC and Support are lane opponents
    # so standard 2v2 deaths are not misclassified as ganks.
    opponent_of: dict[int, int] = {}
    lane_opponents_of: dict[int, set[int]] = {}
    role_to_pids: dict[tuple[int, str], int] = {}
    for pid, p in participants_by_id.items():
        role_to_pids[(p["team_id"], p["role"])] = pid
    for pid, p in participants_by_id.items():
        enemy_team = 200 if p["team_id"] == 100 else 100
        opp = role_to_pids.get((enemy_team, p["role"]))
        if opp is not None:
            opponent_of[pid] = opp
        if p["role"] in ("BOTTOM", "UTILITY"):
            lane_set = {
                role_to_pids[(enemy_team, r)]
                for r in ("BOTTOM", "UTILITY")
                if (enemy_team, r) in role_to_pids
            }
        else:
            lane_set = {opp} if opp is not None else set()
        lane_opponents_of[pid] = lane_set

    for frame_idx, key_gold, key_cs, set_cs10 in (
        (10, "gd10", "csd10", True),
        (14, "gd14", None, False),
    ):
        if frame_idx >= len(frames):
            continue
        pframes = frames[frame_idx].get("participantFrames") or {}
        for pid in participants_by_id:
            pf = pframes.get(str(pid))
            if not pf:
                continue
            my_gold = int(pf.get("totalGold", 0))
            my_cs = _participant_frame_cs(pf)
            if set_cs10:
                out[pid]["cs10"] = my_cs
            opp_id = opponent_of.get(pid)
            if opp_id is not None and str(opp_id) in pframes:
                opp_pf = pframes[str(opp_id)]
                out[pid][key_gold] = my_gold - int(opp_pf.get("totalGold", 0))
                if key_cs is not None:
                    out[pid][key_cs] = my_cs - _participant_frame_cs(opp_pf)

    # Events: pre-10m deaths (gank detection via non-lane-opponent enemy involvement),
    # item purchase order, and major objective participations.
    for frame in frames:
        for ev in frame.get("events") or []:
            etype = ev.get("type")
            ts = int(ev.get("timestamp", 0))
            if etype == "CHAMPION_KILL" and ts < 600_000:
                victim = int(ev.get("victimId", 0))
                if victim in out:
                    out[victim]["deaths_pre10"] += 1
                    lane_opps = lane_opponents_of.get(victim, set())
                    attackers = [int(ev.get("killerId", 0))] + [
                        int(a) for a in ev.get("assistingParticipantIds") or []
                    ]
                    if any(a > 0 and a not in lane_opps for a in attackers):
                        out[victim]["gank_deaths_pre10"] += 1
            elif etype == "ITEM_PURCHASED":
                pid = int(ev.get("participantId", 0))
                item_id = int(ev.get("itemId", 0))
                if pid in out and item_id > 0:
                    order = out[pid]["purchase_order"]
                    if len(order) < 60:
                        order.append(item_id)
            elif etype == "ITEM_UNDO":
                pid = int(ev.get("participantId", 0))
                before_id = int(ev.get("beforeId", 0))
                after_id = int(ev.get("afterId", 0))
                if pid in out:
                    order = out[pid]["purchase_order"]
                    if before_id > 0:
                        for idx in range(len(order) - 1, -1, -1):
                            if order[idx] == before_id:
                                order.pop(idx)
                                break
                    if after_id > 0 and len(order) < 60:
                        order.append(after_id)
            elif etype == "SKILL_LEVEL_UP":
                if ev.get("levelUpType") == "NORMAL":
                    pid = int(ev.get("participantId", 0))
                    slot = int(ev.get("skillSlot", 0))
                    if pid in out and slot in (1, 2, 3, 4):
                        out[pid]["skill_levels"].append(slot)
            elif etype == "ELITE_MONSTER_KILL":
                if ev.get("monsterType") not in _MAJOR_MONSTERS:
                    continue
                involved = [int(ev.get("killerId", 0))] + [
                    int(a) for a in ev.get("assistingParticipantIds") or []
                ]
                for pid in involved:
                    if pid in out:
                        out[pid]["obj_participations"] += 1

    return out


def _derive_skill_order(skill_levels: list[int]) -> str | None:
    """Derives max order like 'Q > E > W' from timeline SKILL_LEVEL_UP events."""
    if not skill_levels:
        return None
    slot_map = {1: "Q", 2: "W", 3: "E"}
    counts = {1: 0, 2: 0, 3: 0}
    maxed_at: dict[int, int] = {}
    for idx, slot in enumerate(skill_levels):
        if slot not in slot_map:
            continue
        counts[slot] += 1
        if counts[slot] == 5 and slot not in maxed_at:
            maxed_at[slot] = idx
    if not any(v >= 2 for v in counts.values()):
        return None
    ordered = sorted(
        (1, 2, 3),
        key=lambda s: (0 if s in maxed_at else 1, maxed_at.get(s, 999), -counts[s], s),
    )
    return " > ".join(slot_map[s] for s in ordered)


def extract_match_record(
    match_json: dict[str, Any],
    timeline_json: dict[str, Any] | None,
    *,
    region: str,
    elo_tier: str,
    min_duration_sec: int = 300,
) -> dict[str, Any] | None:
    """Extract a compact SR match record; return None for remakes, non-SR queues, or missing roles."""
    info = match_json.get("info") or {}
    queue_id = int(info.get("queueId", 0))
    duration = int(info.get("gameDuration", 0))
    if queue_id not in ALLOWED_SR_QUEUES or duration < min_duration_sec:
        return None

    patch = normalize_patch(info.get("gameVersion"))
    if not patch:
        return None

    raw_participants = info.get("participants") or []
    if len(raw_participants) != 10:
        return None

    team_dmg: dict[int, int] = defaultdict(int)
    by_id: dict[int, dict[str, Any]] = {}
    for p in raw_participants:
        role = normalize_role(p.get("teamPosition"))
        if not role:
            return None
        pid = int(p["participantId"])
        team_id = int(p["teamId"])
        dmg = int(p.get("totalDamageDealtToChampions", 0))
        team_dmg[team_id] += dmg
        by_id[pid] = {
            "raw": p,
            "team_id": team_id,
            "role": role,
            "dmg": dmg,
        }

    tl_features = (
        _extract_timeline_features(timeline_json, by_id)
        if timeline_json is not None
        else None
    )
    minutes = max(duration / 60.0, 1.0)

    participants: list[dict[str, Any]] = []
    for pid, meta in by_id.items():
        p = meta["raw"]
        team_id = meta["team_id"]
        cs_total = int(p.get("totalMinionsKilled", 0)) + int(
            p.get("neutralMinionsKilled", 0)
        )
        challenges = p.get("challenges") or {}
        final_items = [
            int(p.get(f"item{i}", 0)) for i in range(6) if int(p.get(f"item{i}", 0)) > 0
        ]
        tl = tl_features[pid] if tl_features is not None else {}
        final_set = set(final_items)
        filtered_order: list[int] = []
        seen_items: set[int] = set()
        for item_id in tl.get("purchase_order", []):
            if item_id in final_set and item_id not in seen_items:
                filtered_order.append(item_id)
                seen_items.add(item_id)
        t_dmg = team_dmg[team_id]
        participants.append(
            {
                "participant_id": pid,
                "team_id": team_id,
                "champ_id": int(p["championId"]),
                "role": meta["role"],
                "win": bool(p.get("win", False)),
                "kills": int(p.get("kills", 0)),
                "deaths": int(p.get("deaths", 0)),
                "assists": int(p.get("assists", 0)),
                "cs_per_min": round(cs_total / minutes, 2),
                "vision_per_min": round(int(p.get("visionScore", 0)) / minutes, 2),
                "kp": float(challenges.get("killParticipation", 0.0)),
                "dmg_share": round(meta["dmg"] / t_dmg, 4) if t_dmg > 0 else 0.0,
                "spells": sorted([int(p.get("summoner1Id", 0)), int(p.get("summoner2Id", 0))]),
                "final_items": final_items,
                "runes": _extract_rune_signature(p.get("perks") or {}),
                "cs10": tl.get("cs10"),
                "gd10": tl.get("gd10"),
                "csd10": tl.get("csd10"),
                "gd14": tl.get("gd14"),
                "deaths_pre10": tl.get("deaths_pre10"),
                "gank_deaths_pre10": tl.get("gank_deaths_pre10"),
                "obj_participations": tl.get("obj_participations"),
                "purchase_order": filtered_order,
                "skill_order": _derive_skill_order(tl.get("skill_levels") or []),
            }
        )

    bans: list[int] = []
    for team in info.get("teams") or []:
        for ban in team.get("bans") or []:
            cid = int(ban.get("championId", -1))
            if cid > 0:
                bans.append(cid)

    return {
        "match_id": str(match_json.get("metadata", {}).get("matchId", "")),
        "patch": patch,
        "queue_id": queue_id,
        "region": region.upper(),
        "elo_tier": elo_tier.upper(),
        "duration_sec": duration,
        "bans": bans,
        "participants": participants,
    }


def _fetch_seed_puuids(
    client: RiotClient, platform_host: str, elo_tier: str, max_players: int = 80
) -> list[str]:
    tier = elo_tier.upper()
    if tier in _HIGH_ELO_TIERS:
        url = f"{platform_host}/lol/league/v4/{tier.lower()}leagues/by-queue/RANKED_SOLO_5x5"
        data = client.get_json(url)
        entries = data.get("entries", []) if isinstance(data, dict) else []
    else:
        url = f"{platform_host}/lol/league/v4/entries/RANKED_SOLO_5x5/{tier}/II?page=1"
        data = client.get_json(url)
        entries = data if isinstance(data, list) else []

    puuids: list[str] = []
    for entry in entries[:max_players]:
        if isinstance(entry, dict) and entry.get("puuid"):
            puuids.append(str(entry["puuid"]))
    return puuids


def sample_region_matches(
    client: RiotClient,
    region: str,
    elo_tiers: list[str],
    *,
    seen_match_ids: set[str],
    max_new_matches: int,
    min_duration_sec: int = 300,
    matches_per_player: int = 8,
) -> list[dict[str, Any]]:
    """Sample Match-V5 matches + timelines incrementally, returning partial progress on 429."""
    platform = region.upper()
    routing = platform_to_routing(platform)
    platform_host = f"https://{platform.lower()}.api.riotgames.com"
    routing_host = f"https://{routing}.api.riotgames.com"

    collected: list[dict[str, Any]] = []
    local_seen = set(seen_match_ids)

    try:
        num_tiers = len(elo_tiers)
        if num_tiers == 0 or max_new_matches <= 0:
            return collected
        base_quota, remainder = divmod(max_new_matches, num_tiers)
        for idx, tier in enumerate(elo_tiers):
            tier_quota = base_quota + (1 if idx < remainder else 0)
            if tier_quota <= 0:
                continue
            tier_collected = 0
            puuids = _fetch_seed_puuids(client, platform_host, tier)
            bucket_label = "MASTER+" if tier.upper() in _HIGH_ELO_TIERS else tier.upper()
            for puuid in puuids:
                if tier_collected >= tier_quota:
                    break
                ids_url = (
                    f"{routing_host}/lol/match/v5/matches/by-puuid/{puuid}/ids"
                    f"?queue=420&start=0&count={matches_per_player}"
                )
                match_ids = client.get_json(ids_url)
                if not isinstance(match_ids, list):
                    continue
                for mid in match_ids:
                    if tier_collected >= tier_quota:
                        break
                    if mid in local_seen:
                        continue
                    local_seen.add(mid)
                    match_json = client.get_json(f"{routing_host}/lol/match/v5/matches/{mid}")
                    if not isinstance(match_json, dict):
                        continue
                    tl_json = client.get_json(
                        f"{routing_host}/lol/match/v5/matches/{mid}/timeline"
                    )
                    try:
                        record = extract_match_record(
                            match_json,
                            tl_json if isinstance(tl_json, dict) else None,
                            region=platform,
                            elo_tier=bucket_label,
                            min_duration_sec=min_duration_sec,
                        )
                    except (KeyError, TypeError, ValueError):
                        continue
                    if record is not None:
                        collected.append(record)
                        tier_collected += 1
    except RiotAuthError:
        raise
    except (RiotRateLimitedError, RiotClientError):
        return collected

    return collected
