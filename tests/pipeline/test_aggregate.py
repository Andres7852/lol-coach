import json

from pipeline.aggregate import aggregate_pro_games, aggregate_soloq_records


def _record(match_id: str, region: str, elo_tier: str, *, cs10: int | None = 80) -> dict:
    runes = {
        "primary_style": 8100,
        "primary_perks": [8112, 8126, 8138, 8106],
        "secondary_style": 8200,
        "secondary_perks": [8226, 8237],
        "stat_perks": [5008, 5008, 5001],
    }

    def p(team_id: int, cid: int, role: str, win: bool, items: list[int], gd10: int | None):
        return {
            "team_id": team_id,
            "champ_id": cid,
            "role": role,
            "win": win,
            "cs_per_min": 7.5,
            "vision_per_min": 1.1,
            "kp": 0.55,
            "dmg_share": 0.25,
            "spells": [4, 14],
            "final_items": items,
            "runes": runes,
            "cs10": cs10,
            "gd10": gd10,
            "csd10": 10 if gd10 is not None else None,
            "gd14": gd10,
            "deaths_pre10": 0 if cs10 is not None else None,
            "gank_deaths_pre10": 0 if cs10 is not None else None,
            "obj_participations": 1 if cs10 is not None else None,
            "purchase_order": items[:2],
        }

    return {
        "match_id": match_id,
        "patch": "16.1",
        "region": region,
        "elo_tier": elo_tier,
        "bans": [777],
        "participants": [
            p(100, 266, "TOP", True, [6692, 3071], 300 if cs10 is not None else None),
            p(100, 254, "JUNGLE", True, [6692, 3071], 100 if cs10 is not None else None),
            p(100, 103, "MIDDLE", True, [6655, 3020, 3089], 400 if cs10 is not None else None),
            p(100, 222, "BOTTOM", True, [3031, 3085], 200 if cs10 is not None else None),
            p(100, 111, "UTILITY", True, [3190, 3109], 0 if cs10 is not None else None),
            p(200, 897, "TOP", False, [6665], -300 if cs10 is not None else None),
            p(200, 113, "JUNGLE", False, [6665], -100 if cs10 is not None else None),
            p(200, 61, "MIDDLE", False, [6655, 3020], -400 if cs10 is not None else None),
            p(200, 145, "BOTTOM", False, [3031], -200 if cs10 is not None else None),
            p(200, 526, "UTILITY", False, [3190], 0 if cs10 is not None else None),
        ],
    }


def test_aggregate_soloq_computes_matchups_synergies_and_benchmarks():
    records = [
        _record("KR_1", "KR", "MASTER+", cs10=80),
        _record("EUW_1", "EUW1", "MASTER+", cs10=90),
        _record("LA1_1", "LA1", "GOLD", cs10=60),
    ]
    tables = aggregate_soloq_records(records)

    ahri_global = next(
        r
        for r in tables["champion_role_stats"]
        if r["region_group"] == "GLOBAL_HIGH" and r["champ_id"] == 103
    )
    assert ahri_global["games"] == 2
    assert ahri_global["wins"] == 2

    matchup = next(
        r
        for r in tables["matchup_stats"]
        if r["region_group"] == "GLOBAL_HIGH"
        and r["champ_id"] == 103
        and r["enemy_champ_id"] == 61
    )
    assert matchup["games"] == 2
    assert matchup["avg_gd10"] == 400.0
    assert matchup["avg_csd10"] == 10.0

    # Canonical ordering for synergies: champ_a < champ_b
    assert all(r["champ_a"] < r["champ_b"] for r in tables["synergy_stats"])

    # Separate benchmarks for GLOBAL_HIGH MASTER+ vs LA1 GOLD
    bm_global = next(
        r
        for r in tables["role_benchmarks"]
        if r["region_group"] == "GLOBAL_HIGH"
        and r["role"] == "MIDDLE"
        and r["champ_id"] == 0
        and r["metric"] == "cs10"
    )
    bm_la1 = next(
        r
        for r in tables["role_benchmarks"]
        if r["region_group"] == "LA1"
        and r["elo_tier"] == "GOLD"
        and r["role"] == "MIDDLE"
        and r["champ_id"] == 0
        and r["metric"] == "cs10"
    )
    assert bm_global["p50"] == 85.0
    assert bm_la1["p50"] == 60.0


def test_aggregate_soloq_skips_null_timeline_metrics_in_averages():
    records = [
        _record("KR_1", "KR", "MASTER+", cs10=90),
        _record("KR_2", "KR", "MASTER+", cs10=None),
    ]
    tables = aggregate_soloq_records(records)
    bm = next(
        r
        for r in tables["role_benchmarks"]
        if r["region_group"] == "GLOBAL_HIGH"
        and r["role"] == "MIDDLE"
        and r["champ_id"] == 103
        and r["metric"] == "cs10"
    )
    assert bm["samples"] == 1
    assert bm["p50"] == 90.0


def test_recommended_builds_groups_rune_pages_and_items_by_frequency():
    tables = aggregate_soloq_records([_record("KR_1", "KR", "MASTER+"), _record("KR_2", "KR", "MASTER+")])
    build = next(
        r
        for r in tables["recommended_builds"]
        if r["region_group"] == "GLOBAL_HIGH" and r["champ_id"] == 103 and r["enemy_champ_id"] == 0
    )
    assert build["games"] == 2
    core_items = json.loads(build["core_items_json"])
    assert core_items[0]["items"] == [6655, 3020]
    assert core_items[0]["games"] == 2
    assert core_items[0]["wins"] == 2
    rune_pages = json.loads(build["rune_pages_json"])
    assert rune_pages[0]["wins"] == 2


def test_recommended_builds_tracks_mixed_wins_and_tiebreaks_by_wins():
    r1 = _record("KR_1", "KR", "MASTER+")
    r2 = _record("KR_2", "KR", "MASTER+")
    r3 = _record("KR_3", "KR", "MASTER+")
    r4 = _record("KR_4", "KR", "MASTER+")

    for rec, items, win in (
        (r1, [6655, 3020], False),
        (r2, [6655, 3020], False),
        (r3, [4645, 3020], True),
        (r4, [4645, 3020], False),
    ):
        ahri = next(p for p in rec["participants"] if p["champ_id"] == 103)
        ahri["purchase_order"] = items
        ahri["final_items"] = items
        ahri["win"] = win

    tables = aggregate_soloq_records([r1, r2, r3, r4])
    build = next(
        r
        for r in tables["recommended_builds"]
        if r["region_group"] == "GLOBAL_HIGH" and r["champ_id"] == 103 and r["enemy_champ_id"] == 0
    )
    cores = json.loads(build["core_items_json"])
    # Both have 2 games; [4645, 3020] has 1 win vs 0 so it ranks first.
    assert cores[0]["items"] == [4645, 3020]
    assert cores[0]["games"] == 2
    assert cores[0]["wins"] == 1
    assert cores[1]["items"] == [6655, 3020]
    assert cores[1]["wins"] == 0


def test_aggregate_filters_consumables_and_starters_when_item_gold_provided():
    rec = _record("KR_1", "KR", "MASTER+")
    lee = next(p for p in rec["participants"] if p["champ_id"] == 254)
    # Control Ward (2055), Doran's Blade (1055), Long Sword (1036), Eclipse (6692), Black Cleaver (3071), Sundered Sky (6610), Sterak (3053)
    lee["purchase_order"] = [2055, 1055, 1036, 6692, 3071, 6610, 3053]
    lee["final_items"] = [2055, 1055, 1036, 6692, 3071, 6610, 3053]
    item_gold = {
        2055: 75,
        1055: 450,
        1036: 350,
        6692: 2900,
        3071: 3000,
        6610: 3100,
        3053: 3200,
    }
    tables = aggregate_soloq_records([rec], item_gold=item_gold)
    build = next(
        r
        for r in tables["recommended_builds"]
        if r["region_group"] == "GLOBAL_HIGH" and r["champ_id"] == 254 and r["enemy_champ_id"] == 0
    )
    assert json.loads(build["core_items_json"])[0]["items"] == [6692, 3071, 6610]
    assert json.loads(build["situational_items_json"])[0]["items"] == [3053]


def test_aggregate_includes_na1_master_in_global_high_and_skill_orders():
    from pipeline.ingest_matches import _derive_skill_order

    assert _derive_skill_order([1, 2, 3, 1, 1, 4, 1, 3, 1, 3, 4, 3, 3, 2, 2]) == "Q > E > W"
    rec = _record("NA1_1", "NA1", "MASTER+")
    ahri = next(p for p in rec["participants"] if p["champ_id"] == 103)
    ahri["skill_order"] = "Q > W > E"
    tables = aggregate_soloq_records([rec])
    assert any(
        r["region_group"] == "GLOBAL_HIGH" and r["champ_id"] == 103
        for r in tables["champion_role_stats"]
    )
    so_rows = [r for r in tables["champion_skill_orders"] if r["champ_id"] == 103]
    assert len(so_rows) == 1
    assert so_rows[0]["skill_order"] == "Q > W > E"
    assert so_rows[0]["games"] == 1
    assert so_rows[0]["wins"] == 1


def test_situational_items_uses_purchase_order_not_inventory_slots():
    rec = _record("KR_1", "KR", "MASTER+")
    ahri = next(p for p in rec["participants"] if p["champ_id"] == 103)
    # Player rearranged boots to slot 5; purchase order has true build sequence.
    ahri["final_items"] = [3157, 3089, 4645, 6655, 3135, 3020]
    ahri["purchase_order"] = [6655, 3020, 3089, 3157, 4645, 3135]
    tables = aggregate_soloq_records([rec])
    build = next(
        r
        for r in tables["recommended_builds"]
        if r["region_group"] == "GLOBAL_HIGH" and r["champ_id"] == 103 and r["enemy_champ_id"] == 0
    )
    assert json.loads(build["core_items_json"])[0]["items"] == [6655, 3020, 3089]
    assert json.loads(build["situational_items_json"])[0]["items"] == [3157, 4645, 3135]


def test_aggregate_pro_games_maps_champion_names_and_skips_unknowns():
    games = [
        {
            "game_id": "G1",
            "patch": "16.1",
            "league": "LCK",
            "date": "2026-12-10",
            "winning_side": 1,
            "blue_picks": ["K'Sante", "Vi", "Azir", "UnknownChamp", "Rell"],
            "red_picks": ["Aatrox", "Sejuani", "Orianna", "Kai'Sa", "Nautilus"],
            "blue_bans": ["Yone"],
            "red_bans": [],
        }
    ]
    name_map = {
        "k'sante": 897,
        "vi": 254,
        "azir": 268,
        "rell": 526,
        "aatrox": 266,
        "sejuani": 113,
        "orianna": 61,
        "kai'sa": 145,
        "nautilus": 111,
        "yone": 777,
    }
    tables = aggregate_pro_games(games, name_map)
    assert all(r["source"] == "pro" for r in tables["champion_role_stats"])
    assert any(r["champ_id"] == 268 and r["wins"] == 1 for r in tables["champion_role_stats"])
    assert any(r["champ_id"] == 777 and r["bans"] == 1 for r in tables["champion_role_stats"])
    assert not any(r["champ_id"] == 145 and r["role"] == "BOTTOM" and r["games"] > 1 for r in tables["champion_role_stats"])
