import httpx

from pipeline.ingest_matches import extract_match_record, sample_region_matches
from pipeline.riot_client import RiotClient


def _make_participant(
    pid: int,
    team_id: int,
    champ_id: int,
    pos: str,
    win: bool,
    *,
    kills: int = 3,
    deaths: int = 2,
    assists: int = 5,
    cs: int = 180,
    vision: int = 22,
    dmg: int = 18000,
    items: list[int] | None = None,
) -> dict:
    item_list = items or [6655, 3020, 3089, 0, 0, 0, 3340]
    return {
        "participantId": pid,
        "teamId": team_id,
        "championId": champ_id,
        "teamPosition": pos,
        "win": win,
        "kills": kills,
        "deaths": deaths,
        "assists": assists,
        "totalMinionsKilled": cs,
        "neutralMinionsKilled": 0,
        "visionScore": vision,
        "totalDamageDealtToChampions": dmg,
        "summoner1Id": 4,
        "summoner2Id": 14,
        "item0": item_list[0],
        "item1": item_list[1],
        "item2": item_list[2],
        "item3": item_list[3],
        "item4": item_list[4],
        "item5": item_list[5],
        "item6": item_list[6],
        "perks": {
            "styles": [
                {
                    "style": 8100,
                    "selections": [{"perk": 8112}, {"perk": 8126}, {"perk": 8138}, {"perk": 8106}],
                },
                {
                    "style": 8200,
                    "selections": [{"perk": 8226}, {"perk": 8237}],
                },
            ],
            "statPerks": {"offense": 5008, "flex": 5008, "defense": 5001},
        },
        "challenges": {"killParticipation": 0.55},
    }


def _synthetic_match(queue_id: int = 420, duration: int = 1800, mid_pos: str = "MIDDLE") -> dict:
    participants = [
        _make_participant(1, 100, 266, "TOP", True),
        _make_participant(2, 100, 254, "JUNGLE", True),
        _make_participant(3, 100, 103, mid_pos, True, items=[6655, 3020, 3089, 0, 0, 0, 3340]),
        _make_participant(4, 100, 222, "BOTTOM", True),
        _make_participant(5, 100, 111, "UTILITY", True),
        _make_participant(6, 200, 897, "TOP", False),
        _make_participant(7, 200, 113, "JUNGLE", False),
        _make_participant(8, 200, 61, "MIDDLE", False),
        _make_participant(9, 200, 145, "BOTTOM", False),
        _make_participant(10, 200, 526, "UTILITY", False),
    ]
    return {
        "metadata": {"matchId": "KR_1001"},
        "info": {
            "gameVersion": "16.1.640.1234",
            "gameDuration": duration,
            "queueId": queue_id,
            "teams": [
                {"teamId": 100, "win": True, "bans": [{"championId": 777}]},
                {"teamId": 200, "win": False, "bans": [{"championId": 112}]},
            ],
            "participants": participants,
        },
    }


def _synthetic_timeline() -> dict:
    def pf(gold: int, cs: int, jg: int = 0) -> dict:
        return {"totalGold": gold, "minionsKilled": cs, "jungleMinionsKilled": jg}

    frames = [{"timestamp": i * 60_000, "participantFrames": {}, "events": []} for i in range(15)]
    frames[10]["participantFrames"] = {
        "3": pf(3800, 82),
        "8": pf(3300, 70),
    }
    frames[14]["participantFrames"] = {
        "3": pf(5600, 115),
        "8": pf(4900, 102),
    }
    frames[7]["events"] = [
        {
            "type": "CHAMPION_KILL",
            "timestamp": 420_000,
            "victimId": 8,
            "killerId": 3,
            "assistingParticipantIds": [2],  # blue jungler ganked red mid
        },
        {
            "type": "ITEM_PURCHASED",
            "timestamp": 450_000,
            "participantId": 3,
            "itemId": 6655,
        },
    ]
    frames[12]["events"] = [
        {
            "type": "ITEM_PURCHASED",
            "timestamp": 720_000,
            "participantId": 3,
            "itemId": 3020,
        },
        {
            "type": "ELITE_MONSTER_KILL",
            "timestamp": 730_000,
            "killerTeamId": 100,
            "killerId": 2,
            "assistingParticipantIds": [3],
            "monsterType": "DRAGON",
        },
    ]
    return {"info": {"frames": frames}}


def test_extract_match_record_skips_remake_and_aram():
    assert extract_match_record(_synthetic_match(duration=180), None, region="KR", elo_tier="MASTER+") is None
    assert extract_match_record(_synthetic_match(queue_id=450), None, region="KR", elo_tier="MASTER+") is None


def test_extract_match_record_skips_missing_team_position():
    record = extract_match_record(_synthetic_match(mid_pos=""), None, region="KR", elo_tier="MASTER+")
    assert record is None


def test_extract_match_record_computes_cs10_gd10_gd14_and_deaths_pre10_from_timeline():
    record = extract_match_record(
        _synthetic_match(), _synthetic_timeline(), region="KR", elo_tier="MASTER+"
    )
    assert record is not None
    assert record["patch"] == "16.1"
    assert record["region"] == "KR"
    assert record["elo_tier"] == "MASTER+"
    by_id = {p["participant_id"]: p for p in record["participants"]}
    ahri = by_id[3]
    ori = by_id[8]
    assert ahri["cs10"] == 82
    assert ahri["gd10"] == 500
    assert ahri["csd10"] == 12
    assert ahri["gd14"] == 700
    assert ahri["purchase_order"] == [6655, 3020]
    assert ahri["obj_participations"] == 1
    assert ori["deaths_pre10"] == 1
    assert ori["gank_deaths_pre10"] == 1


def test_extract_match_record_handles_missing_timeline_gracefully():
    record = extract_match_record(_synthetic_match(), None, region="LA1", elo_tier="GOLD")
    assert record is not None
    ahri = next(p for p in record["participants"] if p["champ_id"] == 103)
    assert ahri["cs10"] is None
    assert ahri["gd10"] is None
    assert ahri["deaths_pre10"] is None
    assert ahri["win"] is True


def test_sample_region_matches_returns_partial_on_rate_limit():
    calls = 0

    def handler(request: httpx.Request) -> httpx.Response:
        nonlocal calls
        url = str(request.url)
        if "challengerleagues" in url:
            return httpx.Response(200, json={"entries": [{"puuid": "p1"}]})
        if "/ids?" in url:
            return httpx.Response(200, json=["KR_1", "KR_2"])
        if url.endswith("/matches/KR_1"):
            return httpx.Response(200, json=_synthetic_match())
        if url.endswith("/matches/KR_1/timeline"):
            return httpx.Response(200, json=_synthetic_timeline())
        if url.endswith("/matches/KR_2"):
            calls += 1
            return httpx.Response(429, headers={"Retry-After": "0"})
        return httpx.Response(404)

    with RiotClient(
        "RGAPI-test",
        max_retries=1,
        transport=httpx.MockTransport(handler),
        sleep_fn=lambda _: None,
    ) as client:
        records = sample_region_matches(
            client,
            "KR",
            ["CHALLENGER"],
            seen_match_ids=set(),
            max_new_matches=5,
        )

    assert len(records) == 1
    assert records[0]["match_id"] == "KR_1001"
    assert calls >= 1


def test_bot_lane_2v2_death_is_not_counted_as_gank():
    match = _synthetic_match()
    tl = _synthetic_timeline()
    # Bot ADC (9) killed by blue ADC (4) + blue Support (5): pure 2v2, not a gank.
    tl["info"]["frames"][5]["events"] = [
        {
            "type": "CHAMPION_KILL",
            "timestamp": 300_000,
            "victimId": 9,
            "killerId": 4,
            "assistingParticipantIds": [5],
        }
    ]
    record = extract_match_record(match, tl, region="KR", elo_tier="MASTER+")
    assert record is not None
    kaisa = next(p for p in record["participants"] if p["participant_id"] == 9)
    assert kaisa["deaths_pre10"] == 1
    assert kaisa["gank_deaths_pre10"] == 0


def test_purchase_order_handles_undo_and_filters_to_final_completed_items():
    match = _synthetic_match()
    tl = _synthetic_timeline()
    # Starter/potions, an undone buy, then real completed items in final_items ([6655, 3020, 3089]).
    tl["info"]["frames"][1]["events"] = [
        {"type": "ITEM_PURCHASED", "timestamp": 10_000, "participantId": 3, "itemId": 1056},
        {"type": "ITEM_PURCHASED", "timestamp": 11_000, "participantId": 3, "itemId": 2003},
        {"type": "ITEM_PURCHASED", "timestamp": 12_000, "participantId": 3, "itemId": 3089},
        {"type": "ITEM_UNDO", "timestamp": 13_000, "participantId": 3, "beforeId": 3089, "afterId": 0},
    ]
    tl["info"]["frames"][13]["events"] = [
        {"type": "ITEM_PURCHASED", "timestamp": 800_000, "participantId": 3, "itemId": 3089},
    ]
    record = extract_match_record(match, tl, region="KR", elo_tier="MASTER+")
    assert record is not None
    ahri = next(p for p in record["participants"] if p["participant_id"] == 3)
    assert ahri["purchase_order"] == [6655, 3020, 3089]


def test_sample_region_matches_distributes_quota_across_tiers():
    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if "challengerleagues" in url:
            return httpx.Response(200, json={"entries": [{"puuid": "c1"}]})
        if "grandmasterleagues" in url:
            return httpx.Response(200, json={"entries": [{"puuid": "gm1"}]})
        if "/by-puuid/c1/ids" in url:
            return httpx.Response(200, json=["KR_C1", "KR_C2", "KR_C3"])
        if "/by-puuid/gm1/ids" in url:
            return httpx.Response(200, json=["KR_GM1", "KR_GM2"])
        if "/matches/KR_" in url and not url.endswith("/timeline"):
            mid = url.rsplit("/", 1)[-1]
            m = _synthetic_match()
            m["metadata"]["matchId"] = mid
            return httpx.Response(200, json=m)
        if url.endswith("/timeline"):
            return httpx.Response(200, json=_synthetic_timeline())
        return httpx.Response(404)

    with RiotClient(
        "RGAPI-test",
        transport=httpx.MockTransport(handler),
        sleep_fn=lambda _: None,
    ) as client:
        records = sample_region_matches(
            client,
            "KR",
            ["CHALLENGER", "GRANDMASTER"],
            seen_match_ids=set(),
            max_new_matches=2,
        )

    assert {r["match_id"] for r in records} == {"KR_C1", "KR_GM1"}


def test_sample_region_matches_propagates_auth_error():
    import pytest
    from pipeline.riot_client import RiotAuthError

    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(401, text="expired")

    with RiotClient(
        "RGAPI-expired",
        transport=httpx.MockTransport(handler),
        sleep_fn=lambda _: None,
    ) as client:
        with pytest.raises(RiotAuthError):
            sample_region_matches(
                client, "KR", ["CHALLENGER"], seen_match_ids=set(), max_new_matches=5
            )
