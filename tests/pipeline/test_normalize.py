import pytest

from pipeline.normalize import (
    ALLOWED_SR_QUEUES,
    normalize_patch,
    normalize_role,
    platform_to_routing,
)


@pytest.mark.parametrize(
    "raw,expected",
    [
        ("16.1.1", "16.1"),
        ("16.01", "16.1"),
        ("16.1", "16.1"),
        ("25.S1.2", "25.S1"),
        (" 15.23.621 ", "15.23"),
        ("", None),
        ("invalid", None),
        (None, None),
    ],
)
def test_normalize_patch_variants(raw, expected):
    assert normalize_patch(raw) == expected


@pytest.mark.parametrize(
    "platform,expected",
    [
        ("LA1", "americas"),
        ("la2", "americas"),
        ("NA1", "americas"),
        ("BR1", "americas"),
        ("EUW1", "europe"),
        ("EUN1", "europe"),
        ("KR", "asia"),
        ("JP1", "asia"),
    ],
)
def test_platform_to_routing_all_supported(platform, expected):
    assert platform_to_routing(platform) == expected


def test_platform_to_routing_unknown_raises():
    with pytest.raises(ValueError, match="Unsupported platform"):
        platform_to_routing("ZZ9")


@pytest.mark.parametrize(
    "raw_pos,expected",
    [
        ("TOP", "TOP"),
        ("Top", "TOP"),
        ("JUNGLE", "JUNGLE"),
        ("jng", "JUNGLE"),
        ("MIDDLE", "MIDDLE"),
        ("MID", "MIDDLE"),
        ("BOTTOM", "BOTTOM"),
        ("ADC", "BOTTOM"),
        ("BOT", "BOTTOM"),
        ("UTILITY", "UTILITY"),
        ("SUPPORT", "UTILITY"),
        ("SUP", "UTILITY"),
        ("", None),
        ("UNKNOWN", None),
        (None, None),
    ],
)
def test_normalize_role_variants(raw_pos, expected):
    assert normalize_role(raw_pos) == expected


def test_allowed_sr_queues_contains_standard_draft_queues():
    assert ALLOWED_SR_QUEUES == frozenset({400, 420, 440, 700})
