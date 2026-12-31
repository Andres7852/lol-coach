"""Normalization helpers for patches, regions, roles, and queues."""

from __future__ import annotations

import re

ALLOWED_SR_QUEUES: frozenset[int] = frozenset({400, 420, 440, 700})

PLATFORM_TO_ROUTING: dict[str, str] = {
    "LA1": "americas",
    "LA2": "americas",
    "NA1": "americas",
    "BR1": "americas",
    "EUW1": "europe",
    "EUN1": "europe",
    "TR1": "europe",
    "RU": "europe",
    "KR": "asia",
    "JP1": "asia",
    "OC1": "sea",
    "PH2": "sea",
    "SG2": "sea",
    "TH2": "sea",
    "TW2": "sea",
    "VN2": "sea",
}

_ROLE_MAP: dict[str, str] = {
    "TOP": "TOP",
    "JUNGLE": "JUNGLE",
    "JNG": "JUNGLE",
    "JG": "JUNGLE",
    "MIDDLE": "MIDDLE",
    "MID": "MIDDLE",
    "BOTTOM": "BOTTOM",
    "BOT": "BOTTOM",
    "ADC": "BOTTOM",
    "CARRY": "BOTTOM",
    "UTILITY": "UTILITY",
    "SUPPORT": "UTILITY",
    "SUP": "UTILITY",
    "SUPP": "UTILITY",
}

_NUMERIC_PATCH_RE = re.compile(r"^(\d+)\.(\d+)(?:\.\d+)*$")
_SEASON_PATCH_RE = re.compile(r"^(\d+)\.(S\d+)(?:\.\d+)*$", re.IGNORECASE)


def normalize_patch(raw: str | None) -> str | None:
    """Normalize a patch string to canonical major.minor (e.g. '16.1' or '25.S1')."""
    if not raw:
        return None
    cleaned = raw.strip()
    season_match = _SEASON_PATCH_RE.match(cleaned)
    if season_match:
        return f"{int(season_match.group(1))}.{season_match.group(2).upper()}"
    num_match = _NUMERIC_PATCH_RE.match(cleaned)
    if num_match:
        return f"{int(num_match.group(1))}.{int(num_match.group(2))}"
    return None


def platform_to_routing(platform: str) -> str:
    """Map a Riot platform shard (e.g. LA1, KR, EUW1) to its regional routing host."""
    key = platform.strip().upper()
    try:
        return PLATFORM_TO_ROUTING[key]
    except KeyError as exc:
        raise ValueError(f"Unsupported platform shard: {platform!r}") from exc


def normalize_role(raw_pos: str | None) -> str | None:
    """Normalize Riot/Leaguepedia position labels to TOP|JUNGLE|MIDDLE|BOTTOM|UTILITY."""
    if not raw_pos:
        return None
    return _ROLE_MAP.get(raw_pos.strip().upper())
