"""Pro match ingestor: Leaguepedia Cargo API (daily) + Oracle's Elixir CSV (optional)."""

from __future__ import annotations

import csv
import re
from collections import defaultdict
from pathlib import Path
from typing import Any

import httpx

from pipeline.normalize import normalize_patch, normalize_role

_CARGO_URL = "https://lol.fandom.com/api.php"
_USER_AGENT = "LoLAICoachPersonalPipeline/1.0 (+https://github.com)"
_ORDERED_ROLES: tuple[str, ...] = ("TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY")
_SAFE_TOKEN_RE = re.compile(r"^[A-Za-z0-9 ._-]+$")
_ISO_DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def _split_csv_list(raw: str | None) -> list[str]:
    if not raw:
        return []
    return [part.strip() for part in raw.split(",") if part.strip()]


def _extract_league_from_tournament(tournament: str, leagues: list[str]) -> str:
    upper = tournament.upper()
    for league in leagues:
        if upper.startswith(league.upper()):
            return league
    return tournament.split(" ", 1)[0] if tournament else "UNKNOWN"


def _sanitize_sql_token(value: str) -> str:
    if not _SAFE_TOKEN_RE.match(value):
        raise ValueError(f"Unsafe Cargo query token: {value!r}")
    return value


def fetch_leaguepedia_games(
    client: httpx.Client,
    leagues: list[str],
    since_date: str,
    page_size: int = 500,
) -> list[dict[str, Any]]:
    """Fetch paginated pro ScoreboardGames from Leaguepedia Cargo API."""
    if not leagues:
        return []
    if not _ISO_DATE_RE.match(since_date):
        raise ValueError(f"since_date must be YYYY-MM-DD, got {since_date!r}")

    league_clauses = " OR ".join(
        f'SG.Tournament LIKE "{_sanitize_sql_token(lg)}%"' for lg in leagues
    )
    where = f'SG.DateTime_UTC >= "{since_date} 00:00:00" AND ({league_clauses})'

    games: list[dict[str, Any]] = []
    offset = 0
    headers = {"User-Agent": _USER_AGENT}

    while True:
        resp = client.get(
            _CARGO_URL,
            params={
                "action": "cargoquery",
                "format": "json",
                "tables": "ScoreboardGames=SG",
                "fields": (
                    "SG.GameId,SG.Patch,SG.Tournament,SG.DateTime_UTC,"
                    "SG.Winner,SG.Team1Picks,SG.Team2Picks,SG.Team1Bans,SG.Team2Bans"
                ),
                "where": where,
                "order_by": "SG.DateTime_UTC ASC",
                "limit": str(page_size),
                "offset": str(offset),
            },
            headers=headers,
        )
        resp.raise_for_status()
        rows = resp.json().get("cargoquery") or []
        if not rows:
            break

        for entry in rows:
            row = entry.get("title") or {}
            patch = normalize_patch(row.get("Patch"))
            blue_picks = _split_csv_list(row.get("Team1Picks"))
            red_picks = _split_csv_list(row.get("Team2Picks"))
            winner_raw = str(row.get("Winner", "")).strip()
            if not patch or len(blue_picks) != 5 or len(red_picks) != 5:
                continue
            if winner_raw not in ("1", "2"):
                continue
            tournament = str(row.get("Tournament", ""))
            games.append(
                {
                    "game_id": str(row.get("GameId", "")),
                    "patch": patch,
                    "league": _extract_league_from_tournament(tournament, leagues),
                    "date": str(row.get("DateTime UTC", ""))[:10],
                    "winning_side": int(winner_raw),
                    "blue_picks": blue_picks,
                    "red_picks": red_picks,
                    "blue_bans": _split_csv_list(row.get("Team1Bans")),
                    "red_bans": _split_csv_list(row.get("Team2Bans")),
                }
            )

        if len(rows) < page_size:
            break
        offset += page_size

    return games


def parse_oracles_elixir_csv(
    csv_path: Path, leagues: list[str], since_date: str
) -> list[dict[str, Any]]:
    """Parse an optional Oracle's Elixir CSV file into normalized pro-game dicts."""
    allowed_leagues = {lg.upper() for lg in leagues}
    grouped: dict[str, dict[str, Any]] = defaultdict(
        lambda: {
            "patch": None,
            "league": "",
            "date": "",
            "winning_side": None,
            "blue_roles": {},
            "red_roles": {},
            "blue_bans": [],
            "red_bans": [],
        }
    )

    with csv_path.open("r", encoding="utf-8-sig", newline="") as fh:
        for row in csv.DictReader(fh):
            league = (row.get("league") or "").strip()
            date_str = (row.get("date") or "")[:10]
            if league.upper() not in allowed_leagues or date_str < since_date:
                continue
            gid = (row.get("gameid") or "").strip()
            if not gid:
                continue
            bucket = grouped[gid]
            bucket["league"] = league
            bucket["date"] = date_str
            bucket["patch"] = normalize_patch(row.get("patch"))

            side = (row.get("side") or "").strip().lower()
            pos_raw = (row.get("position") or "").strip().lower()
            if pos_raw == "team":
                bans = [
                    (row.get(f"ban{i}") or "").strip()
                    for i in range(1, 6)
                    if (row.get(f"ban{i}") or "").strip()
                ]
                if side == "blue":
                    bucket["blue_bans"] = bans
                    if str(row.get("result", "")).strip() == "1":
                        bucket["winning_side"] = 1
                elif side == "red":
                    bucket["red_bans"] = bans
                    if str(row.get("result", "")).strip() == "1":
                        bucket["winning_side"] = 2
                continue

            role = normalize_role(pos_raw)
            champ = (row.get("champion") or "").strip()
            if not role or not champ:
                continue
            if side == "blue":
                bucket["blue_roles"][role] = champ
            elif side == "red":
                bucket["red_roles"][role] = champ

    results: list[dict[str, Any]] = []
    for gid, bucket in grouped.items():
        if not bucket["patch"] or bucket["winning_side"] not in (1, 2):
            continue
        blue_picks = [bucket["blue_roles"].get(r) for r in _ORDERED_ROLES]
        red_picks = [bucket["red_roles"].get(r) for r in _ORDERED_ROLES]
        if any(p is None for p in blue_picks) or any(p is None for p in red_picks):
            continue
        results.append(
            {
                "game_id": gid,
                "patch": bucket["patch"],
                "league": bucket["league"],
                "date": bucket["date"],
                "winning_side": bucket["winning_side"],
                "blue_picks": blue_picks,
                "red_picks": red_picks,
                "blue_bans": bucket["blue_bans"],
                "red_bans": bucket["red_bans"],
            }
        )
    return results
