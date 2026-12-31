import sqlite3

import httpx

from pipeline.ingest_ddragon import (
    fetch_latest_patch,
    fetch_static_data,
    write_static_data,
)
from pipeline.schema import init_snapshot_db


def _make_mock_transport() -> httpx.MockTransport:
    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if url.endswith("/api/versions.json"):
            return httpx.Response(200, json=["16.1.1", "15.24.1"])
        if url.endswith("/champion.json"):
            return httpx.Response(
                200,
                json={
                    "data": {
                        "Ahri": {
                            "id": "Ahri",
                            "key": "103",
                            "name": "Ahri",
                            "title": "la Vastaya de Nueve Colas",
                            "tags": ["Mage", "Assassin"],
                            "info": {"attack": 3, "defense": 4, "magic": 8},
                        },
                        "Jinx": {
                            "id": "Jinx",
                            "key": "222",
                            "name": "Jinx",
                            "title": "la Bala Perdida",
                            "tags": ["Marksman"],
                            "info": {"attack": 9, "defense": 2, "magic": 4},
                        },
                        "Kaisa": {
                            "id": "Kaisa",
                            "key": "145",
                            "name": "Kai'Sa",
                            "title": "la Hija del Vacío",
                            "tags": ["Marksman", "Mage"],
                            "info": {"attack": 8, "defense": 5, "magic": 7},
                        },
                    }
                },
            )
        if url.endswith("/item.json"):
            return httpx.Response(
                200,
                json={
                    "data": {
                        "3089": {
                            "name": "Sombrero Mortífero de Rabadon",
                            "gold": {"total": 3600, "purchasable": True},
                            "tags": ["SpellDamage"],
                            "stats": {"FlatMagicDamageMod": 130},
                        }
                    }
                },
            )
        if url.endswith("/runesReforged.json"):
            return httpx.Response(
                200,
                json=[
                    {
                        "id": 8100,
                        "name": "Dominación",
                        "slots": [
                            {
                                "runes": [
                                    {
                                        "id": 8112,
                                        "name": "Electrocutar",
                                        "icon": "perk-images/Styles/Domination/Electrocute/Electrocute.png",
                                    }
                                ]
                            }
                        ],
                    }
                ],
            )
        if url.endswith("/summoner.json"):
            return httpx.Response(
                200,
                json={
                    "data": {
                        "SummonerFlash": {
                            "key": "4",
                            "id": "SummonerFlash",
                            "name": "Destello",
                        }
                    }
                },
            )
        return httpx.Response(404)

    return httpx.MockTransport(handler)


def test_fetch_latest_patch_picks_first_entry():
    with httpx.Client(transport=_make_mock_transport()) as client:
        assert fetch_latest_patch(client) == "16.1.1"


def test_fetch_static_data_parses_champion_tags_and_damage_profile():
    with httpx.Client(transport=_make_mock_transport()) as client:
        data = fetch_static_data(client, "16.1.1", locale="es_MX")

    by_id = {row["champ_id"]: row for row in data["champions"]}
    assert by_id[103]["name"] == "Ahri"
    assert by_id[103]["damage_hint"] == "AP"
    assert by_id[222]["damage_hint"] == "AD"
    assert by_id[145]["damage_hint"] == "HYBRID"
    assert data["items"][0]["item_id"] == 3089
    assert data["runes"][0]["rune_id"] == 8112
    assert data["runes"][0]["tree_name"] == "Dominación"
    assert data["summoner_spells"][0]["spell_id"] == 4


def test_write_static_data_populates_all_four_tables_idempotently():
    with httpx.Client(transport=_make_mock_transport()) as client:
        data = fetch_static_data(client, "16.1.1", locale="es_MX")

    conn = sqlite3.connect(":memory:")
    try:
        init_snapshot_db(conn)
        write_static_data(conn, data)
        write_static_data(conn, data)
        assert conn.execute("SELECT COUNT(*) FROM champions").fetchone()[0] == 3
        assert conn.execute("SELECT COUNT(*) FROM items").fetchone()[0] == 1
        assert conn.execute("SELECT COUNT(*) FROM runes").fetchone()[0] == 1
        assert conn.execute("SELECT COUNT(*) FROM summoner_spells").fetchone()[0] == 1
    finally:
        conn.close()
