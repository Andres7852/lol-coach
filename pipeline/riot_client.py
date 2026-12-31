"""Rate-limited Riot API HTTP client with 429/5xx retry and secret scrubbing."""

from __future__ import annotations

import time
from collections import deque
from collections.abc import Callable
from typing import Any

import httpx


class RiotClientError(RuntimeError):
    """Base error raised for non-recoverable Riot API failures."""


class RiotRateLimitedError(RiotClientError):
    """Raised when Riot API rate limits persist beyond max retries."""


class RiotAuthError(RiotClientError):
    """Raised when Riot API rejects credentials (HTTP 401/403)."""


def _scrub(text: str, secret: str) -> str:
    return text.replace(secret, "[REDACTED]") if secret else text


def _parse_retry_after(header_value: str | None, fallback: float) -> float:
    if not header_value:
        return fallback
    try:
        return max(0.0, float(header_value.strip()))
    except ValueError:
        return fallback


class RiotClient:
    """Synchronous Riot API client enforcing dual sliding-window rate limits."""

    def __init__(
        self,
        api_key: str,
        *,
        burst_per_sec: int = 18,
        per_two_min: int = 95,
        max_retries: int = 3,
        timeout_sec: float = 15.0,
        transport: httpx.BaseTransport | None = None,
        sleep_fn: Callable[[float], None] = time.sleep,
        clock_fn: Callable[[], float] = time.monotonic,
    ) -> None:
        if not api_key or not api_key.strip():
            raise ValueError("Riot API key must be non-empty")
        self._api_key = api_key.strip()
        self._burst_limit = burst_per_sec
        self._two_min_limit = per_two_min
        self._max_retries = max_retries
        self._sleep = sleep_fn
        self._clock = clock_fn
        self._short_window: deque[float] = deque()
        self._long_window: deque[float] = deque()
        self._http = httpx.Client(
            headers={"X-Riot-Token": self._api_key, "Accept": "application/json"},
            timeout=timeout_sec,
            transport=transport,
        )

    def __enter__(self) -> RiotClient:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()

    def close(self) -> None:
        self._http.close()

    def _wait_for_slot(self) -> None:
        while True:
            now = self._clock()
            while self._short_window and now - self._short_window[0] >= 1.0:
                self._short_window.popleft()
            while self._long_window and now - self._long_window[0] >= 120.0:
                self._long_window.popleft()

            wait_sec = 0.0
            if len(self._short_window) >= self._burst_limit:
                wait_sec = max(wait_sec, 1.0 - (now - self._short_window[0]))
            if len(self._long_window) >= self._two_min_limit:
                wait_sec = max(wait_sec, 120.0 - (now - self._long_window[0]))

            if wait_sec <= 0.0:
                self._short_window.append(now)
                self._long_window.append(now)
                return
            self._sleep(wait_sec)

    def get_json(self, url: str) -> dict[str, Any] | list[Any] | None:
        """GET JSON from Riot API, returning None on HTTP 404."""
        for attempt in range(self._max_retries + 1):
            self._wait_for_slot()
            try:
                response = self._http.get(url)
            except httpx.HTTPError as exc:
                if attempt >= self._max_retries:
                    raise RiotClientError(
                        _scrub(f"Network error calling {url}: {exc}", self._api_key)
                    ) from None
                self._sleep(float(2**attempt))
                continue

            status = response.status_code
            if status == 404:
                return None
            if status == 429:
                if attempt >= self._max_retries:
                    raise RiotRateLimitedError(
                        f"HTTP 429 rate limited calling {url} after {self._max_retries} retries"
                    )
                delay = _parse_retry_after(
                    response.headers.get("Retry-After"), float(2**attempt)
                )
                self._sleep(delay)
                continue
            if 500 <= status < 600:
                if attempt >= self._max_retries:
                    raise RiotClientError(
                        f"HTTP {status} from Riot API calling {url} after {self._max_retries} retries"
                    )
                self._sleep(float(2**attempt))
                continue
            if status in (401, 403):
                safe_body = _scrub(response.text[:200], self._api_key)
                raise RiotAuthError(f"HTTP {status} calling {url}: {safe_body}")
            if status >= 400:
                safe_body = _scrub(response.text[:200], self._api_key)
                raise RiotClientError(f"HTTP {status} calling {url}: {safe_body}")

            try:
                return response.json()
            except ValueError as exc:
                raise RiotClientError(
                    _scrub(f"Invalid JSON calling {url}: {exc}", self._api_key)
                ) from None

        raise RiotClientError(f"Unexpected retry exhaustion calling {url}")
