use crate::riot_api::{LeagueEntryDto, RiotApiClient, RiotApiError};
use crate::user_db::{
    self, MasteryRecord, SummonerProfile, UserDbError,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use thiserror::Error;

pub const DEFAULT_INITIAL_MATCH_COUNT: usize = 30;
pub const DEFAULT_EAGER_TIMELINE_COUNT: usize = 10;

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("Database error: {0}")]
    Db(#[from] UserDbError),
    #[error("Riot API error: {0}")]
    Riot(#[from] RiotApiError),
    #[error("Database lock poisoned")]
    LockPoisoned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncSummary {
    pub fetched_matches: usize,
    pub skipped_cached: usize,
    pub fetched_timelines: usize,
    pub masteries_updated: usize,
}

fn format_rank(entries: &[LeagueEntryDto], queue: &str) -> (Option<String>, Option<i64>) {
    entries
        .iter()
        .find(|e| e.queue_type == queue)
        .map(|e| (Some(format!("{} {}", e.tier, e.rank)), Some(e.league_points)))
        .unwrap_or((None, None))
}

/// Builds a compact JSON summary for a single participant inside a Riot Match-V5 payload.
pub fn compact_match_summary(match_json: &serde_json::Value, target_puuid: &str) -> Option<(i64, String, i64, i64, String)> {
    let info = match_json.get("info")?;
    let queue_id = info.get("queueId").and_then(|v| v.as_i64()).unwrap_or(0);
    let game_creation = info.get("gameCreation").and_then(|v| v.as_i64()).unwrap_or(0);
    let duration_sec = info.get("gameDuration").and_then(|v| v.as_i64()).unwrap_or(0);
    let version = info.get("gameVersion").and_then(|v| v.as_str()).unwrap_or("");
    let patch: String = version.split('.').take(2).collect::<Vec<_>>().join(".");

    let participant = info
        .get("participants")
        .and_then(|v| v.as_array())?
        .iter()
        .find(|p| p.get("puuid").and_then(|v| v.as_str()) == Some(target_puuid))?;

    let summary = serde_json::json!({
        "championId": participant.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
        "championName": participant.get("championName").and_then(|v| v.as_str()).unwrap_or(""),
        "teamPosition": participant.get("teamPosition").and_then(|v| v.as_str()).unwrap_or(""),
        "win": participant.get("win").and_then(|v| v.as_bool()).unwrap_or(false),
        "kills": participant.get("kills").and_then(|v| v.as_i64()).unwrap_or(0),
        "deaths": participant.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0),
        "assists": participant.get("assists").and_then(|v| v.as_i64()).unwrap_or(0),
        "cs": participant.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
            + participant.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0),
        "visionScore": participant.get("visionScore").and_then(|v| v.as_i64()).unwrap_or(0),
    });

    Some((queue_id, patch, game_creation, duration_sec, summary.to_string()))
}

pub async fn sync_profile_and_matches(
    db: &Mutex<Connection>,
    riot: &RiotApiClient,
    puuid: &str,
    riot_id: &str,
    region: &str,
    verified_source: &str,
    profile_icon_id: i64,
    summoner_level: i64,
    start: usize,
    count: usize,
    timeline_depth: usize,
    on_progress: impl Fn(usize, usize, &str),
) -> Result<SyncSummary, SyncError> {
    let entries = riot.league_entries_by_puuid(region, puuid).await?;
    let (solo_rank, solo_lp) = format_rank(&entries, "RANKED_SOLO_5x5");
    let (flex_rank, flex_lp) = format_rank(&entries, "RANKED_FLEX_SR");

    let profile = SummonerProfile {
        puuid: puuid.to_string(),
        riot_id: riot_id.to_string(),
        region: region.to_string(),
        profile_icon_id,
        summoner_level,
        solo_rank,
        solo_lp,
        flex_rank,
        flex_lp,
        verified_source: verified_source.to_string(),
        last_synced: user_db::now_iso(),
    };
    {
        let conn = db.lock().map_err(|_| SyncError::LockPoisoned)?;
        user_db::upsert_profile(&conn, &profile)?;
    }

    let masteries = riot.champion_masteries(region, puuid).await?;
    let mastery_rows: Vec<MasteryRecord> = masteries
        .into_iter()
        .map(|m| MasteryRecord {
            puuid: puuid.to_string(),
            champ_id: m.champion_id,
            mastery_level: m.champion_level,
            mastery_points: m.champion_points,
            last_play_time: m.last_play_time,
        })
        .collect();
    let masteries_updated = mastery_rows.len();
    {
        let conn = db.lock().map_err(|_| SyncError::LockPoisoned)?;
        user_db::upsert_masteries(&conn, &mastery_rows)?;
    }

    let match_ids = riot.match_ids_by_puuid(region, puuid, start, count).await?;
    let total = match_ids.len();
    let mut fetched_matches = 0usize;
    let mut skipped_cached = 0usize;
    let mut fetched_timelines = 0usize;

    for (idx, mid) in match_ids.iter().enumerate() {
        on_progress(idx + 1, total, mid);
        let (exists, has_tl) = {
            let conn = db.lock().map_err(|_| SyncError::LockPoisoned)?;
            (
                user_db::has_match(&conn, mid)?,
                user_db::has_match_timeline(&conn, mid)?,
            )
        };

        if exists {
            skipped_cached += 1;
        } else if let Some(match_json) = riot.match_by_id(region, mid).await? {
            if let Some((queue_id, patch, game_creation, duration_sec, summary_json)) =
                compact_match_summary(&match_json, puuid)
            {
                let conn = db.lock().map_err(|_| SyncError::LockPoisoned)?;
                if user_db::insert_match_immutable(
                    &conn,
                    mid,
                    queue_id,
                    &patch,
                    game_creation,
                    duration_sec,
                    &summary_json,
                )? {
                    fetched_matches += 1;
                }
            }
        }

        if idx < timeline_depth && !has_tl {
            if let Some(tl_json) = riot.match_timeline_by_id(region, mid).await? {
                let conn = db.lock().map_err(|_| SyncError::LockPoisoned)?;
                user_db::insert_match_timeline(&conn, mid, &tl_json.to_string())?;
                fetched_timelines += 1;
            }
        }
    }

    Ok(SyncSummary {
        fetched_matches,
        skipped_cached,
        fetched_timelines,
        masteries_updated,
    })
}

pub async fn sync_friend_pool(
    db: &Mutex<Connection>,
    riot: &RiotApiClient,
    riot_id: &str,
    region: &str,
    preferred_roles: Vec<String>,
) -> Result<user_db::FriendEntry, SyncError> {
    let account = riot
        .account_by_riot_id(region, riot_id)
        .await?
        .ok_or_else(|| RiotApiError::InvalidRiotId(format!("No encontrado: {riot_id}")))?;
    let masteries = riot.champion_masteries(region, &account.puuid).await?;
    let top_pool: Vec<serde_json::Value> = masteries
        .into_iter()
        .take(15)
        .map(|m| {
            serde_json::json!({
                "champ_id": m.champion_id,
                "level": m.champion_level,
                "points": m.champion_points,
                "last_play_time": m.last_play_time
            })
        })
        .collect();
    let entry = user_db::FriendEntry {
        riot_id: format!("{}#{}", account.game_name, account.tag_line),
        puuid: Some(account.puuid),
        region: region.to_string(),
        preferred_roles,
        cached_pool_json: serde_json::to_string(&top_pool).unwrap_or_else(|_| "[]".into()),
        last_synced: Some(user_db::now_iso()),
    };
    let conn = db.lock().map_err(|_| SyncError::LockPoisoned)?;
    user_db::upsert_friend(&conn, &entry)?;
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_match_summary_extracts_target_player() {
        let match_json = serde_json::json!({
            "info": {
                "queueId": 420,
                "gameCreation": 1700000000000i64,
                "gameDuration": 1850,
                "gameVersion": "16.1.640.123",
                "participants": [
                    {
                        "puuid": "other",
                        "championId": 61,
                        "win": false
                    },
                    {
                        "puuid": "me",
                        "championId": 103,
                        "championName": "Ahri",
                        "teamPosition": "MIDDLE",
                        "win": true,
                        "kills": 8,
                        "deaths": 2,
                        "assists": 6,
                        "totalMinionsKilled": 190,
                        "neutralMinionsKilled": 12,
                        "visionScore": 28
                    }
                ]
            }
        });
        let (q, patch, _, dur, json_str) =
            compact_match_summary(&match_json, "me").expect("summary");
        assert_eq!(q, 420);
        assert_eq!(patch, "16.1");
        assert_eq!(dur, 1850);
        let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("json");
        assert_eq!(parsed["championName"], "Ahri");
        assert_eq!(parsed["cs"], 202);
        assert_eq!(parsed["win"], true);
    }
}
