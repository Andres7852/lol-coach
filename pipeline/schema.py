"""SQLite schema and integrity helpers for read-only snapshot.db."""

from __future__ import annotations

import sqlite3
from pathlib import Path

SCHEMA_VERSION = 1

SNAPSHOT_TABLES: tuple[str, ...] = (
    "meta",
    "champions",
    "items",
    "runes",
    "summoner_spells",
    "champion_role_stats",
    "matchup_stats",
    "synergy_stats",
    "recommended_builds",
    "role_benchmarks",
)

_SCHEMA_SQL = """
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS champions (
    champ_id INTEGER PRIMARY KEY,
    key_name TEXT NOT NULL,
    name TEXT NOT NULL,
    title TEXT NOT NULL,
    tags_json TEXT NOT NULL,
    damage_hint TEXT NOT NULL,
    attack_stat INTEGER NOT NULL,
    magic_stat INTEGER NOT NULL,
    defense_stat INTEGER NOT NULL,
    icon_url TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS items (
    item_id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    total_gold INTEGER NOT NULL,
    tags_json TEXT NOT NULL,
    stats_json TEXT NOT NULL,
    purchasable INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS runes (
    rune_id INTEGER PRIMARY KEY,
    tree_id INTEGER NOT NULL,
    tree_name TEXT NOT NULL,
    slot INTEGER NOT NULL,
    name TEXT NOT NULL,
    icon_path TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS summoner_spells (
    spell_id INTEGER PRIMARY KEY,
    key_name TEXT NOT NULL,
    name TEXT NOT NULL,
    icon_url TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS champion_role_stats (
    patch TEXT NOT NULL,
    region_group TEXT NOT NULL,
    role TEXT NOT NULL,
    elo_tier TEXT NOT NULL,
    champ_id INTEGER NOT NULL,
    source TEXT NOT NULL,
    games INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    picks INTEGER NOT NULL,
    bans INTEGER NOT NULL,
    PRIMARY KEY (patch, region_group, role, elo_tier, champ_id, source)
);

CREATE TABLE IF NOT EXISTS matchup_stats (
    patch TEXT NOT NULL,
    region_group TEXT NOT NULL,
    champ_id INTEGER NOT NULL,
    role TEXT NOT NULL,
    enemy_champ_id INTEGER NOT NULL,
    enemy_role TEXT NOT NULL,
    source TEXT NOT NULL,
    games INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    avg_gd10 REAL,
    avg_csd10 REAL,
    PRIMARY KEY (patch, region_group, champ_id, role, enemy_champ_id, enemy_role, source)
);

CREATE TABLE IF NOT EXISTS synergy_stats (
    patch TEXT NOT NULL,
    region_group TEXT NOT NULL,
    champ_a INTEGER NOT NULL,
    role_a TEXT NOT NULL,
    champ_b INTEGER NOT NULL,
    role_b TEXT NOT NULL,
    source TEXT NOT NULL,
    games INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    PRIMARY KEY (patch, region_group, champ_a, role_a, champ_b, role_b, source)
);

CREATE TABLE IF NOT EXISTS recommended_builds (
    patch TEXT NOT NULL,
    region_group TEXT NOT NULL,
    champ_id INTEGER NOT NULL,
    role TEXT NOT NULL,
    enemy_champ_id INTEGER NOT NULL DEFAULT 0,
    rune_pages_json TEXT NOT NULL,
    spells_json TEXT NOT NULL,
    core_items_json TEXT NOT NULL,
    situational_items_json TEXT NOT NULL,
    games INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    PRIMARY KEY (patch, region_group, champ_id, role, enemy_champ_id)
);

CREATE TABLE IF NOT EXISTS role_benchmarks (
    patch TEXT NOT NULL,
    region_group TEXT NOT NULL,
    role TEXT NOT NULL,
    elo_tier TEXT NOT NULL,
    champ_id INTEGER NOT NULL DEFAULT 0,
    metric TEXT NOT NULL,
    samples INTEGER NOT NULL,
    p25 REAL NOT NULL,
    p50 REAL NOT NULL,
    p75 REAL NOT NULL,
    PRIMARY KEY (patch, region_group, role, elo_tier, champ_id, metric)
);

CREATE TABLE IF NOT EXISTS champion_skill_orders (
    patch TEXT NOT NULL,
    region_group TEXT NOT NULL,
    champ_id INTEGER NOT NULL,
    role TEXT NOT NULL,
    skill_order TEXT NOT NULL,
    games INTEGER NOT NULL,
    wins INTEGER NOT NULL,
    PRIMARY KEY (patch, region_group, champ_id, role, skill_order)
);

CREATE INDEX IF NOT EXISTS idx_champ_role_lookup
    ON champion_role_stats (champ_id, role, source);
CREATE INDEX IF NOT EXISTS idx_champ_role_slice
    ON champion_role_stats (patch, region_group, elo_tier, role);
CREATE INDEX IF NOT EXISTS idx_matchup_lookup
    ON matchup_stats (champ_id, role, enemy_champ_id);
CREATE INDEX IF NOT EXISTS idx_synergy_lookup
    ON synergy_stats (champ_a, champ_b);
CREATE INDEX IF NOT EXISTS idx_benchmarks_slice
    ON role_benchmarks (patch, region_group, elo_tier, role, champ_id);
"""


def init_snapshot_db(conn: sqlite3.Connection) -> None:
    """Create all snapshot tables and indexes idempotently."""
    conn.executescript(_SCHEMA_SQL)
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('schema_version', ?)",
        (str(SCHEMA_VERSION),),
    )


def verify_snapshot_db(path: Path) -> bool:
    """Return True iff path exists, is a readable SQLite DB, passes integrity_check, and has all tables."""
    if not path.is_file():
        return False
    conn: sqlite3.Connection | None = None
    try:
        conn = sqlite3.connect(f"file:{path.as_posix()}?mode=ro", uri=True)
        check = conn.execute("PRAGMA integrity_check").fetchone()
        if not check or check[0] != "ok":
            return False
        existing = {
            row[0]
            for row in conn.execute(
                "SELECT name FROM sqlite_master WHERE type='table'"
            ).fetchall()
        }
        return set(SNAPSHOT_TABLES).issubset(existing)
    except sqlite3.DatabaseError:
        return False
    finally:
        if conn is not None:
            conn.close()
