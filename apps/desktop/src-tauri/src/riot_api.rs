use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RiotApiError {
    #[error("Unsupported platform shard: {0}")]
    UnsupportedPlatform(String),
    #[error("Invalid Riot ID format (expected Nombre#TAG): {0}")]
    InvalidRiotId(String),
    #[error("Riot API key rejected (HTTP {0})")]
    AuthRejected(u16),
    #[error("Riot API rate limit exceeded after retries")]
    RateLimited,
    #[error("HTTP error calling Riot API: {0}")]
    Http(String),
    #[error("Invalid JSON from Riot API: {0}")]
    Decode(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiotAccountDto {
    pub puuid: String,
    #[serde(rename = "gameName")]
    pub game_name: String,
    #[serde(rename = "tagLine")]
    pub tag_line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeagueEntryDto {
    #[serde(rename = "queueType")]
    pub queue_type: String,
    pub tier: String,
    pub rank: String,
    #[serde(rename = "leaguePoints")]
    pub league_points: i64,
    pub wins: i64,
    pub losses: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionMasteryDto {
    #[serde(rename = "championId")]
    pub champion_id: i64,
    #[serde(rename = "championLevel")]
    pub champion_level: i64,
    #[serde(rename = "championPoints")]
    pub champion_points: i64,
    #[serde(rename = "lastPlayTime")]
    pub last_play_time: i64,
}

pub fn platform_to_routing(platform: &str) -> Result<&'static str, RiotApiError> {
    match platform.trim().to_ascii_uppercase().as_str() {
        "LA1" | "LA2" | "NA1" | "BR1" => Ok("americas"),
        "EUW1" | "EUN1" | "TR1" | "RU" => Ok("europe"),
        "KR" | "JP1" => Ok("asia"),
        "OC1" | "PH2" | "SG2" | "TH2" | "TW2" | "VN2" => Ok("sea"),
        other => Err(RiotApiError::UnsupportedPlatform(other.to_string())),
    }
}

pub fn split_riot_id(riot_id: &str) -> Result<(&str, &str), RiotApiError> {
    let trimmed = riot_id.trim();
    let (name, tag) = trimmed
        .split_once('#')
        .ok_or_else(|| RiotApiError::InvalidRiotId(trimmed.to_string()))?;
    if name.trim().is_empty() || tag.trim().is_empty() {
        return Err(RiotApiError::InvalidRiotId(trimmed.to_string()));
    }
    Ok((name.trim(), tag.trim()))
}

fn scrub(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        text.to_string()
    } else {
        text.replace(secret, "[REDACTED]")
    }
}

struct RateLimiter {
    short_window: VecDeque<Instant>,
    long_window: VecDeque<Instant>,
    burst_limit: usize,
    two_min_limit: usize,
}

impl RateLimiter {
    fn new(burst_limit: usize, two_min_limit: usize) -> Self {
        Self {
            short_window: VecDeque::new(),
            long_window: VecDeque::new(),
            burst_limit,
            two_min_limit,
        }
    }

    fn next_wait(&mut self, now: Instant) -> Duration {
        while let Some(&t) = self.short_window.front() {
            if now.duration_since(t) >= Duration::from_secs(1) {
                self.short_window.pop_front();
            } else {
                break;
            }
        }
        while let Some(&t) = self.long_window.front() {
            if now.duration_since(t) >= Duration::from_secs(120) {
                self.long_window.pop_front();
            } else {
                break;
            }
        }

        let mut wait = Duration::ZERO;
        if self.short_window.len() >= self.burst_limit {
            if let Some(&first) = self.short_window.front() {
                wait = wait.max(Duration::from_secs(1).saturating_sub(now.duration_since(first)));
            }
        }
        if self.long_window.len() >= self.two_min_limit {
            if let Some(&first) = self.long_window.front() {
                wait = wait.max(Duration::from_secs(120).saturating_sub(now.duration_since(first)));
            }
        }
        if wait.is_zero() {
            self.short_window.push_back(now);
            self.long_window.push_back(now);
        }
        wait
    }
}

pub struct RiotApiClient {
    api_key: String,
    http: reqwest::Client,
    limiter: Mutex<RateLimiter>,
    max_retries: usize,
    base_url_override: Option<String>,
}

impl RiotApiClient {
    pub fn new(api_key: String, http: reqwest::Client) -> Result<Self, RiotApiError> {
        let trimmed = api_key.trim().to_string();
        if trimmed.is_empty() {
            return Err(RiotApiError::AuthRejected(401));
        }
        Ok(Self {
            api_key: trimmed,
            http,
            limiter: Mutex::new(RateLimiter::new(18, 95)),
            max_retries: 3,
            base_url_override: None,
        })
    }

    #[cfg(test)]
    fn with_base_override(api_key: String, base_url: String) -> Self {
        Self {
            api_key,
            http: reqwest::Client::new(),
            limiter: Mutex::new(RateLimiter::new(18, 95)),
            max_retries: 2,
            base_url_override: Some(base_url),
        }
    }

    fn platform_host(&self, platform: &str) -> Result<String, RiotApiError> {
        let _ = platform_to_routing(platform)?;
        Ok(self
            .base_url_override
            .clone()
            .unwrap_or_else(|| format!("https://{}.api.riotgames.com", platform.trim().to_ascii_lowercase())))
    }

    fn routing_host(&self, platform: &str) -> Result<String, RiotApiError> {
        let routing = platform_to_routing(platform)?;
        Ok(self
            .base_url_override
            .clone()
            .unwrap_or_else(|| format!("https://{routing}.api.riotgames.com")))
    }

    async fn wait_for_slot(&self) {
        loop {
            let wait = match self.limiter.lock() {
                Ok(mut guard) => guard.next_wait(Instant::now()),
                Err(_) => Duration::from_millis(50),
            };
            if wait.is_zero() {
                return;
            }
            tokio::time::sleep(wait).await;
        }
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<Option<T>, RiotApiError> {
        for attempt in 0..=self.max_retries {
            self.wait_for_slot().await;
            let resp = match self
                .http
                .get(url)
                .header("X-Riot-Token", &self.api_key)
                .send()
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    if attempt >= self.max_retries {
                        return Err(RiotApiError::Http(scrub(&e.to_string(), &self.api_key)));
                    }
                    tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                    continue;
                }
            };

            let status = resp.status().as_u16();
            if status == 404 {
                return Ok(None);
            }
            if status == 401 || status == 403 {
                return Err(RiotApiError::AuthRejected(status));
            }
            if status == 429 {
                if attempt >= self.max_retries {
                    return Err(RiotApiError::RateLimited);
                }
                let retry_after = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(1 << attempt)
                    .min(120);
                tokio::time::sleep(Duration::from_secs(retry_after)).await;
                continue;
            }
            if (500..600).contains(&status) {
                if attempt >= self.max_retries {
                    return Err(RiotApiError::Http(format!("HTTP {status} from Riot API")));
                }
                tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                continue;
            }
            if status >= 400 {
                let body = resp.text().await.unwrap_or_default();
                let scrubbed = scrub(&body, &self.api_key);
                let safe: String = scrubbed.chars().take(160).collect();
                return Err(RiotApiError::Http(format!("HTTP {status}: {safe}")));
            }

            let parsed = resp
                .json::<T>()
                .await
                .map_err(|e| RiotApiError::Decode(scrub(&e.to_string(), &self.api_key)))?;
            return Ok(Some(parsed));
        }
        Err(RiotApiError::RateLimited)
    }

    pub async fn account_by_riot_id(
        &self,
        platform: &str,
        riot_id: &str,
    ) -> Result<Option<RiotAccountDto>, RiotApiError> {
        let (name, tag) = split_riot_id(riot_id)?;
        let host = self.routing_host(platform)?;
        let url = format!(
            "{host}/riot/account/v1/accounts/by-riot-id/{}/{}",
            urlencoding::encode(name),
            urlencoding::encode(tag)
        );
        self.get_json(&url).await
    }

    pub async fn league_entries_by_puuid(
        &self,
        platform: &str,
        puuid: &str,
    ) -> Result<Vec<LeagueEntryDto>, RiotApiError> {
        let host = self.platform_host(platform)?;
        let url = format!(
            "{host}/lol/league/v4/entries/by-puuid/{}",
            urlencoding::encode(puuid)
        );
        Ok(self.get_json(&url).await?.unwrap_or_default())
    }

    pub async fn champion_masteries(
        &self,
        platform: &str,
        puuid: &str,
    ) -> Result<Vec<ChampionMasteryDto>, RiotApiError> {
        let host = self.platform_host(platform)?;
        let url = format!(
            "{host}/lol/champion-mastery/v4/champion-masteries/by-puuid/{}",
            urlencoding::encode(puuid)
        );
        Ok(self.get_json(&url).await?.unwrap_or_default())
    }

    pub async fn match_ids_by_puuid(
        &self,
        platform: &str,
        puuid: &str,
        start: usize,
        count: usize,
    ) -> Result<Vec<String>, RiotApiError> {
        let host = self.routing_host(platform)?;
        let url = format!(
            "{host}/lol/match/v5/matches/by-puuid/{}/ids?start={start}&count={count}",
            urlencoding::encode(puuid)
        );
        Ok(self.get_json(&url).await?.unwrap_or_default())
    }

    pub async fn match_by_id(
        &self,
        platform: &str,
        match_id: &str,
    ) -> Result<Option<serde_json::Value>, RiotApiError> {
        let host = self.routing_host(platform)?;
        let url = format!(
            "{host}/lol/match/v5/matches/{}",
            urlencoding::encode(match_id)
        );
        self.get_json(&url).await
    }

    pub async fn match_timeline_by_id(
        &self,
        platform: &str,
        match_id: &str,
    ) -> Result<Option<serde_json::Value>, RiotApiError> {
        let host = self.routing_host(platform)?;
        let url = format!(
            "{host}/lol/match/v5/matches/{}/timeline",
            urlencoding::encode(match_id)
        );
        self.get_json(&url).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_server(responses: Vec<(u16, &'static str, &'static str)>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            for (status, extra_header, body) in responses {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 2048];
                let _ = socket.read(&mut buf).await;
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{extra_header}Connection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn routing_and_riot_id_validation() {
        assert_eq!(platform_to_routing("LA1").unwrap(), "americas");
        assert_eq!(platform_to_routing("EUW1").unwrap(), "europe");
        assert_eq!(platform_to_routing("KR").unwrap(), "asia");
        assert!(platform_to_routing("XX9").is_err());
        assert_eq!(split_riot_id("Faker#KR1").unwrap(), ("Faker", "KR1"));
        assert!(split_riot_id("NoTag").is_err());
        let client = RiotApiClient::with_base_override("RGAPI-test".into(), "https://unused".into());
        assert!(client.platform_host("attacker.example#").is_err());
    }

    #[tokio::test]
    async fn retries_429_and_returns_account() {
        let base = spawn_mock_server(vec![
            (429, "Retry-After: 0\r\n", "{}"),
            (
                200,
                "",
                r#"{"puuid":"p1","gameName":"MiNombre","tagLine":"LAN"}"#,
            ),
        ])
        .await;
        let client = RiotApiClient::with_base_override("RGAPI-secret".into(), base);
        let acc = client
            .account_by_riot_id("LA1", "MiNombre#LAN")
            .await
            .expect("ok")
            .expect("some");
        assert_eq!(acc.puuid, "p1");
        assert_eq!(acc.tag_line, "LAN");
    }

    #[tokio::test]
    async fn auth_401_and_403_scrub_secret() {
        let secret = "RGAPI-super-secret-xyz";
        let base = spawn_mock_server(vec![(403, "", "denied RGAPI-super-secret-xyz")]).await;
        let client = RiotApiClient::with_base_override(secret.into(), base);
        let err = client
            .account_by_riot_id("LA1", "A#B")
            .await
            .unwrap_err();
        assert!(matches!(err, RiotApiError::AuthRejected(403)));
        assert!(!err.to_string().contains(secret));
    }

    #[tokio::test]
    async fn returns_none_on_404() {
        let base = spawn_mock_server(vec![(404, "", "{}")]).await;
        let client = RiotApiClient::with_base_override("RGAPI-test".into(), base);
        let res = client
            .match_by_id("LA1", "LA1_999")
            .await
            .expect("ok");
        assert!(res.is_none());
    }
}
