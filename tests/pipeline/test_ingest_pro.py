import csv

import httpx

from pipeline.ingest_pro import fetch_leaguepedia_games, parse_oracles_elixir_csv


def _cargo_row(game_id: str, patch: str, league: str, date: str, winner: str) -> dict:
    return {
        "title": {
            "GameId": game_id,
            "Patch": patch,
            "Tournament": f"{league} 2026 Spring",
            "DateTime UTC": date,
            "Winner": winner,
            "Team1Picks": "K'Sante,Vi,Azir,Varus,Rell",
            "Team2Picks": "Aatrox,Sejuani,Orianna,Kai'Sa,Nautilus",
            "Team1Bans": "Yone,Skarner,Kalista,Aurora,Corki",
            "Team2Bans": "Rumble,Poppy,Ashe,Ambessa,Taliyah",
        }
    }


def test_fetch_leaguepedia_paginates_until_empty():
    offsets: list[str] = []

    def handler(request: httpx.Request) -> httpx.Response:
        offset = request.url.params.get("offset", "0")
        offsets.append(offset)
        if offset == "0":
            return httpx.Response(
                200,
                json={
                    "cargoquery": [
                        _cargo_row("G1", "16.1.1", "LCK", "2026-12-10 10:00:00", "1"),
                        _cargo_row("G2", "16.01", "LEC", "2026-12-11 16:00:00", "2"),
                    ]
                },
            )
        return httpx.Response(
            200,
            json={
                "cargoquery": [
                    _cargo_row("G3", "16.2", "LPL", "2026-12-12 09:00:00", "1"),
                ]
            },
        )

    with httpx.Client(transport=httpx.MockTransport(handler)) as client:
        games = fetch_leaguepedia_games(
            client, ["LCK", "LEC", "LPL"], "2026-12-01", page_size=2
        )

    assert offsets == ["0", "2"]
    assert [g["game_id"] for g in games] == ["G1", "G2", "G3"]
    assert games[0]["patch"] == "16.1"
    assert games[1]["patch"] == "16.1"
    assert games[1]["winning_side"] == 2
    assert len(games[0]["blue_picks"]) == 5


def test_fetch_leaguepedia_handles_empty_result():
    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json={"cargoquery": []})

    with httpx.Client(transport=httpx.MockTransport(handler)) as client:
        assert fetch_leaguepedia_games(client, ["LCK"], "2026-12-01") == []


def test_parse_oracles_elixir_csv_filters_league_and_date(tmp_path):
    csv_path = tmp_path / "oe.csv"
    fieldnames = [
        "gameid",
        "league",
        "date",
        "patch",
        "side",
        "position",
        "champion",
        "result",
        "ban1",
        "ban2",
        "ban3",
        "ban4",
        "ban5",
    ]
    rows = []
    roles = ["top", "jng", "mid", "bot", "sup"]
    blue_champs = ["K'Sante", "Vi", "Azir", "Varus", "Rell"]
    red_champs = ["Aatrox", "Sejuani", "Orianna", "Kai'Sa", "Nautilus"]
    for gid, league, date, patch in [
        ("OE-1", "LCK", "2026-12-15 10:00:00", "16.01"),
        ("OE-OLD", "LCK", "2026-01-01 10:00:00", "15.1"),
        ("OE-IGN", "PCS", "2026-12-15 10:00:00", "16.01"),
    ]:
        for role, champ in zip(roles, blue_champs):
            rows.append(
                {
                    "gameid": gid,
                    "league": league,
                    "date": date,
                    "patch": patch,
                    "side": "Blue",
                    "position": role,
                    "champion": champ,
                    "result": "1",
                }
            )
        for role, champ in zip(roles, red_champs):
            rows.append(
                {
                    "gameid": gid,
                    "league": league,
                    "date": date,
                    "patch": patch,
                    "side": "Red",
                    "position": role,
                    "champion": champ,
                    "result": "0",
                }
            )
        rows.append(
            {
                "gameid": gid,
                "league": league,
                "date": date,
                "patch": patch,
                "side": "Blue",
                "position": "team",
                "champion": "",
                "result": "1",
                "ban1": "Yone",
                "ban2": "Skarner",
                "ban3": "Kalista",
                "ban4": "Aurora",
                "ban5": "Corki",
            }
        )
        rows.append(
            {
                "gameid": gid,
                "league": league,
                "date": date,
                "patch": patch,
                "side": "Red",
                "position": "team",
                "champion": "",
                "result": "0",
                "ban1": "Rumble",
                "ban2": "Poppy",
                "ban3": "Ashe",
                "ban4": "Ambessa",
                "ban5": "Taliyah",
            }
        )

    with csv_path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=fieldnames)
        writer.writeheader()
        writer.writerows(rows)

    games = parse_oracles_elixir_csv(csv_path, ["LCK", "LEC"], "2026-12-01")
    assert len(games) == 1
    game = games[0]
    assert game["game_id"] == "OE-1"
    assert game["patch"] == "16.1"
    assert game["winning_side"] == 1
    assert game["blue_picks"] == blue_champs
    assert game["red_picks"] == red_champs
    assert game["blue_bans"] == ["Yone", "Skarner", "Kalista", "Aurora", "Corki"]
