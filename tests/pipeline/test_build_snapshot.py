import hashlib
import json
import sqlite3

import pytest
import zstandard as zstd

from pipeline.build_snapshot import build_snapshot
from pipeline.schema import verify_snapshot_db


def _sample_static() -> dict:
    return {
        "champions": [
            {
                "champ_id": 103,
                "key_name": "Ahri",
                "name": "Ahri",
                "title": "la Vastaya",
                "tags_json": '["Mage"]',
                "damage_hint": "AP",
                "attack_stat": 3,
                "magic_stat": 8,
                "defense_stat": 4,
                "icon_url": "https://example.com/Ahri.png",
            },
            {
                "champ_id": 61,
                "key_name": "Orianna",
                "name": "Orianna",
                "title": "la Dama Mecánica",
                "tags_json": '["Mage"]',
                "damage_hint": "AP",
                "attack_stat": 4,
                "magic_stat": 7,
                "defense_stat": 3,
                "icon_url": "https://example.com/Orianna.png",
            },
        ],
        "items": [],
        "runes": [],
        "summoner_spells": [],
    }


def _sample_pro_games() -> list[dict]:
    return [
        {
            "game_id": "G1",
            "patch": "16.1",
            "league": "LCK",
            "date": "2026-12-10",
            "winning_side": 1,
            "blue_picks": ["Ahri", "Ahri", "Ahri", "Ahri", "Ahri"],
            "red_picks": ["Orianna", "Orianna", "Orianna", "Orianna", "Orianna"],
            "blue_bans": [],
            "red_bans": [],
        }
    ]


def test_build_snapshot_atomic_write_and_manifest_sha256(tmp_path):
    cfg = tmp_path / "config.yaml"
    cfg.write_text(
        "primary_locale: es_MX\n"
        "global_high_elo_regions: [KR, EUW1]\n"
        "local_region: LA1\n"
        "local_benchmark_tiers: [GOLD]\n"
        "pro_leagues: [LCK]\n"
        "pro_lookback_days: 30\n"
        "max_matches_per_region_run: 10\n"
        "min_game_duration_sec: 300\n"
        "rolling_patches_to_keep: 2\n",
        encoding="utf-8",
    )
    out_dir = tmp_path / "dist"
    manifest = build_snapshot(
        out_dir,
        config_path=cfg,
        skip_riot=True,
        patch_override="16.1.1",
        static_data_override=_sample_static(),
        pro_games_override=_sample_pro_games(),
        soloq_records_override=[],
    )

    zst_path = out_dir / manifest["filename"]
    assert zst_path.is_file()
    assert (out_dir / "manifest.json").is_file()

    actual_sha = hashlib.sha256(zst_path.read_bytes()).hexdigest()
    assert manifest["sha256"] == actual_sha
    assert manifest["patch"] == "16.1"
    assert json.loads((out_dir / "manifest.json").read_text(encoding="utf-8")) == manifest

    db_path = tmp_path / "extracted.db"
    dctx = zstd.ZstdDecompressor()
    db_path.write_bytes(dctx.decompress(zst_path.read_bytes()))
    assert verify_snapshot_db(db_path) is True

    conn = sqlite3.connect(db_path)
    try:
        assert conn.execute("SELECT COUNT(*) FROM champions").fetchone()[0] == 2
    finally:
        conn.close()


def test_build_snapshot_leaves_existing_output_intact_on_failure(tmp_path):
    cfg = tmp_path / "config.yaml"
    cfg.write_text("pro_leagues: [LCK]\n", encoding="utf-8")
    out_dir = tmp_path / "dist"
    out_dir.mkdir()
    sentinel_zst = out_dir / "snapshot.db.zst"
    sentinel_manifest = out_dir / "manifest.json"
    sentinel_zst.write_bytes(b"VALID_OLD_SNAPSHOT")
    sentinel_manifest.write_text('{"snapshot_version":"old"}', encoding="utf-8")

    with pytest.raises(RuntimeError, match="boom"):
        build_snapshot(
            out_dir,
            config_path=cfg,
            skip_riot=True,
            patch_override="16.1.1",
            static_data_override=_sample_static(),
            pro_games_override=_sample_pro_games(),
            soloq_records_override=None,
            _fail_before_swap=True,
        )

    assert sentinel_zst.read_bytes() == b"VALID_OLD_SNAPSHOT"
    assert sentinel_manifest.read_text(encoding="utf-8") == '{"snapshot_version":"old"}'
    assert not list(out_dir.glob("*.tmp*"))


def test_save_rolling_cache_sorts_patches_numerically(tmp_path):
    from pipeline.build_snapshot import _save_rolling_cache

    cache_path = tmp_path / "rolling_matches.jsonl"
    records = [
        {"match_id": "m8", "patch": "16.8"},
        {"match_id": "m9", "patch": "16.9"},
        {"match_id": "m10", "patch": "16.10"},
    ]
    kept = _save_rolling_cache(cache_path, records, keep_patches=2)
    assert {r["patch"] for r in kept} == {"16.9", "16.10"}


def test_build_champ_name_map_matches_english_aliases_and_punctuation():
    from pipeline.build_snapshot import _build_champ_name_map

    champions = [
        {"champ_id": 11, "name": "Maestro Yi", "key_name": "MasterYi"},
        {"champ_id": 20, "name": "Nunu y Willump", "key_name": "Nunu"},
    ]
    english_aliases = {11: "Master Yi", 20: "Nunu & Willump"}
    mapping = _build_champ_name_map(champions, english_names=english_aliases)
    assert mapping["master yi"] == 11
    assert mapping["maestro yi"] == 11
    assert mapping["masteryi"] == 11
    assert mapping["nunu & willump"] == 20
    assert mapping["nunu y willump"] == 20
