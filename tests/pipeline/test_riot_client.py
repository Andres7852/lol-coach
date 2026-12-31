import httpx
import pytest

from pipeline.riot_client import RiotClient, RiotClientError, RiotRateLimitedError


def test_retries_on_429_respects_retry_after():
    calls = 0
    sleeps: list[float] = []

    def handler(request: httpx.Request) -> httpx.Response:
        nonlocal calls
        calls += 1
        assert request.headers["X-Riot-Token"] == "RGAPI-secret-123"
        if calls == 1:
            return httpx.Response(429, headers={"Retry-After": "4"})
        return httpx.Response(200, json={"ok": True})

    with RiotClient(
        "RGAPI-secret-123",
        transport=httpx.MockTransport(handler),
        sleep_fn=sleeps.append,
    ) as client:
        data = client.get_json("https://americas.api.riotgames.com/test")

    assert data == {"ok": True}
    assert calls == 2
    assert 4.0 in sleeps


def test_retries_on_503_with_exponential_backoff():
    calls = 0
    sleeps: list[float] = []

    def handler(_: httpx.Request) -> httpx.Response:
        nonlocal calls
        calls += 1
        if calls < 3:
            return httpx.Response(503)
        return httpx.Response(200, json=[1, 2, 3])

    with RiotClient(
        "RGAPI-secret-123",
        transport=httpx.MockTransport(handler),
        sleep_fn=sleeps.append,
    ) as client:
        data = client.get_json("https://americas.api.riotgames.com/test")

    assert data == [1, 2, 3]
    assert len(sleeps) == 2
    assert sleeps[1] > sleeps[0]


def test_raises_after_exhausted_429_retries():
    sleeps: list[float] = []

    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(429, headers={"Retry-After": "1"})

    with RiotClient(
        "RGAPI-secret-123",
        max_retries=2,
        transport=httpx.MockTransport(handler),
        sleep_fn=sleeps.append,
    ) as client:
        with pytest.raises(RiotRateLimitedError):
            client.get_json("https://americas.api.riotgames.com/test")

    assert len(sleeps) == 2


def test_returns_none_on_404():
    sleeps: list[float] = []

    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(404)

    with RiotClient(
        "RGAPI-secret-123",
        transport=httpx.MockTransport(handler),
        sleep_fn=sleeps.append,
    ) as client:
        result = client.get_json("https://americas.api.riotgames.com/missing")

    assert result is None
    assert sleeps == []


def test_never_leaks_api_key_in_error_message():
    secret = "RGAPI-super-secret-value-xyz"

    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(403, text=f"Denied token {secret}")

    with RiotClient(
        secret,
        transport=httpx.MockTransport(handler),
        sleep_fn=lambda _: None,
    ) as client:
        with pytest.raises(RiotClientError) as exc_info:
            client.get_json("https://americas.api.riotgames.com/forbidden")

    assert secret not in str(exc_info.value)


def test_sliding_window_throttles_burst():
    now = [100.0]
    sleeps: list[float] = []

    def fake_clock() -> float:
        return now[0]

    def fake_sleep(seconds: float) -> None:
        sleeps.append(seconds)
        now[0] += seconds

    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json={"ok": True})

    with RiotClient(
        "RGAPI-test",
        burst_per_sec=2,
        per_two_min=100,
        transport=httpx.MockTransport(handler),
        sleep_fn=fake_sleep,
        clock_fn=fake_clock,
    ) as client:
        client.get_json("https://americas.api.riotgames.com/1")
        client.get_json("https://americas.api.riotgames.com/2")
        client.get_json("https://americas.api.riotgames.com/3")

    assert len(sleeps) == 1
    assert sleeps[0] > 0


def test_raises_auth_error_on_401_and_403():
    from pipeline.riot_client import RiotAuthError

    for status in (401, 403):
        def handler(_: httpx.Request, s: int = status) -> httpx.Response:
            return httpx.Response(s, text="bad key")

        with RiotClient(
            "RGAPI-bad",
            transport=httpx.MockTransport(handler),
            sleep_fn=lambda _: None,
        ) as client:
            with pytest.raises(RiotAuthError):
                client.get_json("https://americas.api.riotgames.com/test")


def test_invalid_json_200_raises_riot_client_error():
    def handler(_: httpx.Request) -> httpx.Response:
        return httpx.Response(200, text="<html>not json</html>")

    with RiotClient(
        "RGAPI-test",
        transport=httpx.MockTransport(handler),
        sleep_fn=lambda _: None,
    ) as client:
        with pytest.raises(RiotClientError, match="Invalid JSON"):
            client.get_json("https://americas.api.riotgames.com/test")
