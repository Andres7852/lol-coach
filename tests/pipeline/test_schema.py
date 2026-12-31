import sqlite3

from pipeline.schema import SCHEMA_VERSION, init_snapshot_db, verify_snapshot_db

EXPECTED_TABLES = {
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
}


def test_schema_version_is_positive_int():
    assert SCHEMA_VERSION == 1


def test_init_snapshot_db_creates_all_spec_tables():
    conn = sqlite3.connect(":memory:")
    try:
        init_snapshot_db(conn)
        rows = conn.execute(
            "SELECT name FROM sqlite_master WHERE type='table'"
        ).fetchall()
        tables = {row[0] for row in rows}
        assert EXPECTED_TABLES.issubset(tables)
    finally:
        conn.close()


def test_matchup_and_synergy_have_patch_column():
    conn = sqlite3.connect(":memory:")
    try:
        init_snapshot_db(conn)
        for table in ("matchup_stats", "synergy_stats"):
            cols = {
                row[1]
                for row in conn.execute(f"PRAGMA table_info({table})").fetchall()
            }
            assert "patch" in cols
    finally:
        conn.close()


def test_verify_snapshot_db_rejects_corrupt_file(tmp_path):
    bad = tmp_path / "corrupt.db"
    bad.write_bytes(b"not a sqlite database at all")
    assert verify_snapshot_db(bad) is False

    missing = tmp_path / "missing.db"
    assert verify_snapshot_db(missing) is False

    good = tmp_path / "good.db"
    conn = sqlite3.connect(good)
    try:
        init_snapshot_db(conn)
        conn.commit()
    finally:
        conn.close()
    assert verify_snapshot_db(good) is True
