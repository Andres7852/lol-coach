"""Localized Data Dragon static data ingestor (champions, items, runes, spells)."""

from __future__ import annotations

import json
import sqlite3
from typing import Any

import httpx

_DDRAGON_BASE = "https://ddragon.leagueoflegends.com"


def _infer_damage_hint(attack: int, magic: int) -> str:
    if attack >= 6 and magic >= 6:
        return "HYBRID"
    if magic > attack:
        return "AP"
    return "AD"


def fetch_latest_patch(client: httpx.Client) -> str:
    """Return the latest live Data Dragon version string (e.g. '16.1.1')."""
    resp = client.get(f"{_DDRAGON_BASE}/api/versions.json")
    resp.raise_for_status()
    versions = resp.json()
    if not versions:
        raise RuntimeError("Data Dragon returned empty versions list")
    return str(versions[0])


def fetch_static_data(
    client: httpx.Client, version: str, locale: str = "es_MX"
) -> dict[str, list[dict[str, Any]]]:
    """Fetch localized champions, items, runes, and summoner spells from Data Dragon."""
    base = f"{_DDRAGON_BASE}/cdn/{version}/data/{locale}"

    champ_resp = client.get(f"{base}/champion.json")
    champ_resp.raise_for_status()
    item_resp = client.get(f"{base}/item.json")
    item_resp.raise_for_status()
    rune_resp = client.get(f"{base}/runesReforged.json")
    rune_resp.raise_for_status()
    spell_resp = client.get(f"{base}/summoner.json")
    spell_resp.raise_for_status()

    champions: list[dict[str, Any]] = []
    for raw in champ_resp.json().get("data", {}).values():
        info = raw.get("info", {})
        attack = int(info.get("attack", 0))
        magic = int(info.get("magic", 0))
        defense = int(info.get("defense", 0))
        key_name = str(raw["id"])
        champions.append(
            {
                "champ_id": int(raw["key"]),
                "key_name": key_name,
                "name": str(raw["name"]),
                "title": str(raw.get("title", "")),
                "tags_json": json.dumps(raw.get("tags", []), ensure_ascii=False),
                "damage_hint": _infer_damage_hint(attack, magic),
                "attack_stat": attack,
                "magic_stat": magic,
                "defense_stat": defense,
                "icon_url": f"{_DDRAGON_BASE}/cdn/{version}/img/champion/{key_name}.png",
            }
        )

    items: list[dict[str, Any]] = []
    for item_id_str, raw in item_resp.json().get("data", {}).items():
        gold = raw.get("gold", {})
        items.append(
            {
                "item_id": int(item_id_str),
                "name": str(raw.get("name", "")),
                "total_gold": int(gold.get("total", 0)),
                "tags_json": json.dumps(raw.get("tags", []), ensure_ascii=False),
                "stats_json": json.dumps(raw.get("stats", {}), ensure_ascii=False),
                "purchasable": 1 if gold.get("purchasable", False) else 0,
            }
        )

    runes: list[dict[str, Any]] = []
    for tree in rune_resp.json():
        tree_id = int(tree["id"])
        tree_name = str(tree["name"])
        for slot_idx, slot in enumerate(tree.get("slots", [])):
            for rune in slot.get("runes", []):
                runes.append(
                    {
                        "rune_id": int(rune["id"]),
                        "tree_id": tree_id,
                        "tree_name": tree_name,
                        "slot": slot_idx,
                        "name": str(rune["name"]),
                        "icon_path": str(rune.get("icon", "")),
                    }
                )

    summoner_spells: list[dict[str, Any]] = []
    for raw in spell_resp.json().get("data", {}).values():
        key_name = str(raw["id"])
        summoner_spells.append(
            {
                "spell_id": int(raw["key"]),
                "key_name": key_name,
                "name": str(raw["name"]),
                "icon_url": f"{_DDRAGON_BASE}/cdn/{version}/img/spell/{key_name}.png",
            }
        )

    return {
        "champions": champions,
        "items": items,
        "runes": runes,
        "summoner_spells": summoner_spells,
    }


def fetch_english_champion_names(client: httpx.Client, version: str) -> dict[int, str]:
    """Fetch champ_id -> en_US display name for matching Leaguepedia/Oracle's Elixir names."""
    resp = client.get(f"{_DDRAGON_BASE}/cdn/{version}/data/en_US/champion.json")
    resp.raise_for_status()
    return {
        int(raw["key"]): str(raw["name"])
        for raw in resp.json().get("data", {}).values()
    }


def write_static_data(
    conn: sqlite3.Connection, data: dict[str, list[dict[str, Any]]]
) -> None:
    """Persist static Data Dragon tables idempotently into snapshot.db."""
    conn.executemany(
        """
        INSERT OR REPLACE INTO champions (
            champ_id, key_name, name, title, tags_json, damage_hint,
            attack_stat, magic_stat, defense_stat, icon_url
        ) VALUES (
            :champ_id, :key_name, :name, :title, :tags_json, :damage_hint,
            :attack_stat, :magic_stat, :defense_stat, :icon_url
        )
        """,
        data.get("champions", []),
    )
    conn.executemany(
        """
        INSERT OR REPLACE INTO items (
            item_id, name, total_gold, tags_json, stats_json, purchasable
        ) VALUES (
            :item_id, :name, :total_gold, :tags_json, :stats_json, :purchasable
        )
        """,
        data.get("items", []),
    )
    conn.executemany(
        """
        INSERT OR REPLACE INTO runes (
            rune_id, tree_id, tree_name, slot, name, icon_path
        ) VALUES (
            :rune_id, :tree_id, :tree_name, :slot, :name, :icon_path
        )
        """,
        data.get("runes", []),
    )
    conn.executemany(
        """
        INSERT OR REPLACE INTO summoner_spells (
            spell_id, key_name, name, icon_url
        ) VALUES (
            :spell_id, :key_name, :name, :icon_url
        )
        """,
        data.get("summoner_spells", []),
    )
