use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UserDbError {
    #[error("SQLite error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub region: String,
    pub saved_riot_id: Option<String>,
    pub saved_puuid: Option<String>,
    pub snapshot_manifest_url: String,
    pub gemini_model: String,
    pub onboarding_done: bool,
    pub flash_key: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            region: "LA1".to_string(),
            saved_riot_id: None,
            saved_puuid: None,
            snapshot_manifest_url:
                "https://github.com/Andres7852/lol-coach/releases/download/snapshot-latest/manifest.json"
                    .to_string(),
            gemini_model: "gemini-3.5-flash".to_string(),
            onboarding_done: false,
            flash_key: "F".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SummonerProfile {
    pub puuid: String,
    pub riot_id: String,
    pub region: String,
    pub profile_icon_id: i64,
    pub summoner_level: i64,
    pub solo_rank: Option<String>,
    pub solo_lp: Option<i64>,
    pub flex_rank: Option<String>,
    pub flex_lp: Option<i64>,
    pub verified_source: String,
    pub last_synced: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MasteryRecord {
    pub puuid: String,
    pub champ_id: i64,
    pub mastery_level: i64,
    pub mastery_points: i64,
    pub last_play_time: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FriendEntry {
    pub riot_id: String,
    pub puuid: Option<String>,
    pub region: String,
    pub preferred_roles: Vec<String>,
    pub cached_pool_json: String,
    pub last_synced: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StoredMatchSummary {
    pub match_id: String,
    pub queue_id: i64,
    pub patch: String,
    pub game_creation: i64,
    pub duration_sec: i64,
    pub summary_json: String,
    pub has_timeline: bool,
}

const USER_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS friends_roster (
    riot_id TEXT PRIMARY KEY,
    puuid TEXT,
    region TEXT NOT NULL,
    preferred_roles_json TEXT NOT NULL,
    cached_pool_json TEXT NOT NULL DEFAULT '[]',
    last_synced TEXT
);

CREATE TABLE IF NOT EXISTS summoner_profiles (
    puuid TEXT PRIMARY KEY,
    riot_id TEXT NOT NULL,
    region TEXT NOT NULL,
    profile_icon_id INTEGER NOT NULL DEFAULT 0,
    summoner_level INTEGER NOT NULL DEFAULT 0,
    solo_rank TEXT,
    solo_lp INTEGER,
    flex_rank TEXT,
    flex_lp INTEGER,
    verified_source TEXT NOT NULL DEFAULT 'riot_id',
    last_synced TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS champion_mastery_cache (
    puuid TEXT NOT NULL,
    champ_id INTEGER NOT NULL,
    mastery_level INTEGER NOT NULL,
    mastery_points INTEGER NOT NULL,
    last_play_time INTEGER NOT NULL,
    PRIMARY KEY (puuid, champ_id)
);

CREATE TABLE IF NOT EXISTS matches (
    match_id TEXT PRIMARY KEY,
    queue_id INTEGER NOT NULL,
    patch TEXT NOT NULL,
    game_creation INTEGER NOT NULL,
    duration_sec INTEGER NOT NULL,
    summary_json TEXT NOT NULL,
    immutable INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS match_timelines (
    match_id TEXT PRIMARY KEY,
    timeline_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS post_game_reports (
    match_id TEXT NOT NULL,
    puuid TEXT NOT NULL,
    deterministic_metrics_json TEXT NOT NULL,
    llm_coaching_md TEXT,
    created_at TEXT NOT NULL,
    PRIMARY KEY (match_id, puuid)
);

CREATE TABLE IF NOT EXISTS draft_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT NOT NULL,
    queue_id INTEGER NOT NULL,
    mode TEXT NOT NULL,
    draft_state_json TEXT NOT NULL,
    recommendations_json TEXT NOT NULL,
    picked_champ_id INTEGER
);

CREATE INDEX IF NOT EXISTS idx_matches_creation ON matches (game_creation DESC);
CREATE INDEX IF NOT EXISTS idx_mastery_points ON champion_mastery_cache (puuid, mastery_points DESC);
"#;

pub fn open_user_db(path: &Path) -> Result<Connection, UserDbError> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    init_user_db(&conn)?;
    Ok(conn)
}

pub fn init_user_db(conn: &Connection) -> Result<(), UserDbError> {
    conn.execute_batch(USER_SCHEMA_SQL)?;
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>, UserDbError> {
    let value = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0))
        .optional()?;
    Ok(value)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<(), UserDbError> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn load_settings(conn: &Connection) -> Result<AppSettings, UserDbError> {
    let mut s = AppSettings::default();
    if let Some(v) = get_setting(conn, "region")? {
        s.region = v;
    }
    s.saved_riot_id = get_setting(conn, "saved_riot_id")?.filter(|v| !v.is_empty());
    s.saved_puuid = get_setting(conn, "saved_puuid")?.filter(|v| !v.is_empty());
    if let Some(v) = get_setting(conn, "snapshot_manifest_url")? {
        if !v.is_empty() {
            s.snapshot_manifest_url = v;
        }
    }
    if let Some(v) = get_setting(conn, "gemini_model")? {
        if !v.is_empty() {
            s.gemini_model = v;
        }
    }
    if let Some(v) = get_setting(conn, "onboarding_done")? {
        s.onboarding_done = v == "true";
    }
    if let Some(v) = get_setting(conn, "flash_key")? {
        if v == "D" || v == "F" {
            s.flash_key = v;
        }
    }
    Ok(s)
}

pub fn save_settings(conn: &Connection, settings: &AppSettings) -> Result<(), UserDbError> {
    set_setting(conn, "region", &settings.region)?;
    set_setting(conn, "saved_riot_id", settings.saved_riot_id.as_deref().unwrap_or(""))?;
    set_setting(conn, "saved_puuid", settings.saved_puuid.as_deref().unwrap_or(""))?;
    set_setting(conn, "snapshot_manifest_url", &settings.snapshot_manifest_url)?;
    set_setting(conn, "gemini_model", &settings.gemini_model)?;
    set_setting(
        conn,
        "onboarding_done",
        if settings.onboarding_done { "true" } else { "false" },
    )?;
    let fk = if settings.flash_key == "D" { "D" } else { "F" };
    set_setting(conn, "flash_key", fk)?;
    Ok(())
}

pub fn upsert_profile(conn: &Connection, profile: &SummonerProfile) -> Result<(), UserDbError> {
    conn.execute(
        "INSERT INTO summoner_profiles (
            puuid, riot_id, region, profile_icon_id, summoner_level,
            solo_rank, solo_lp, flex_rank, flex_lp, verified_source, last_synced
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
        ON CONFLICT(puuid) DO UPDATE SET
            riot_id = excluded.riot_id,
            region = excluded.region,
            profile_icon_id = excluded.profile_icon_id,
            summoner_level = excluded.summoner_level,
            solo_rank = excluded.solo_rank,
            solo_lp = excluded.solo_lp,
            flex_rank = excluded.flex_rank,
            flex_lp = excluded.flex_lp,
            verified_source = excluded.verified_source,
            last_synced = excluded.last_synced",
        params![
            profile.puuid,
            profile.riot_id,
            profile.region,
            profile.profile_icon_id,
            profile.summoner_level,
            profile.solo_rank,
            profile.solo_lp,
            profile.flex_rank,
            profile.flex_lp,
            profile.verified_source,
            profile.last_synced,
        ],
    )?;
    Ok(())
}

pub fn get_profile(conn: &Connection, puuid: &str) -> Result<Option<SummonerProfile>, UserDbError> {
    let row = conn
        .query_row(
            "SELECT puuid, riot_id, region, profile_icon_id, summoner_level,
                    solo_rank, solo_lp, flex_rank, flex_lp, verified_source, last_synced
             FROM summoner_profiles WHERE puuid = ?1",
            [puuid],
            |r| {
                Ok(SummonerProfile {
                    puuid: r.get(0)?,
                    riot_id: r.get(1)?,
                    region: r.get(2)?,
                    profile_icon_id: r.get(3)?,
                    summoner_level: r.get(4)?,
                    solo_rank: r.get(5)?,
                    solo_lp: r.get(6)?,
                    flex_rank: r.get(7)?,
                    flex_lp: r.get(8)?,
                    verified_source: r.get(9)?,
                    last_synced: r.get(10)?,
                })
            },
        )
        .optional()?;
    Ok(row)
}

pub fn upsert_masteries(conn: &Connection, records: &[MasteryRecord]) -> Result<(), UserDbError> {
    let mut stmt = conn.prepare(
        "INSERT INTO champion_mastery_cache (puuid, champ_id, mastery_level, mastery_points, last_play_time)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(puuid, champ_id) DO UPDATE SET
            mastery_level = excluded.mastery_level,
            mastery_points = excluded.mastery_points,
            last_play_time = excluded.last_play_time",
    )?;
    for rec in records {
        stmt.execute(params![
            rec.puuid,
            rec.champ_id,
            rec.mastery_level,
            rec.mastery_points,
            rec.last_play_time,
        ])?;
    }
    Ok(())
}

pub fn list_top_masteries(
    conn: &Connection,
    puuid: &str,
    limit: usize,
) -> Result<Vec<MasteryRecord>, UserDbError> {
    let mut stmt = conn.prepare(
        "SELECT puuid, champ_id, mastery_level, mastery_points, last_play_time
         FROM champion_mastery_cache
         WHERE puuid = ?1
         ORDER BY mastery_points DESC
         LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(params![puuid, limit as i64], |r| {
            Ok(MasteryRecord {
                puuid: r.get(0)?,
                champ_id: r.get(1)?,
                mastery_level: r.get(2)?,
                mastery_points: r.get(3)?,
                last_play_time: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn insert_match_immutable(
    conn: &Connection,
    match_id: &str,
    queue_id: i64,
    patch: &str,
    game_creation: i64,
    duration_sec: i64,
    summary_json: &str,
) -> Result<bool, UserDbError> {
    let changed = conn.execute(
        "INSERT OR IGNORE INTO matches (match_id, queue_id, patch, game_creation, duration_sec, summary_json, immutable)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)",
        params![match_id, queue_id, patch, game_creation, duration_sec, summary_json],
    )?;
    Ok(changed > 0)
}

pub fn has_match(conn: &Connection, match_id: &str) -> Result<bool, UserDbError> {
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM matches WHERE match_id = ?1", [match_id], |r| r.get(0))
        .optional()?;
    Ok(exists.is_some())
}

pub fn has_match_timeline(conn: &Connection, match_id: &str) -> Result<bool, UserDbError> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM match_timelines WHERE match_id = ?1",
            [match_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(exists.is_some())
}

pub fn insert_match_timeline(
    conn: &Connection,
    match_id: &str,
    timeline_json: &str,
) -> Result<(), UserDbError> {
    conn.execute(
        "INSERT OR IGNORE INTO match_timelines (match_id, timeline_json) VALUES (?1, ?2)",
        params![match_id, timeline_json],
    )?;
    Ok(())
}

pub fn list_recent_matches(
    conn: &Connection,
    limit: usize,
    offset: usize,
) -> Result<Vec<StoredMatchSummary>, UserDbError> {
    let mut stmt = conn.prepare(
        "SELECT m.match_id, m.queue_id, m.patch, m.game_creation, m.duration_sec, m.summary_json,
                CASE WHEN t.match_id IS NOT NULL THEN 1 ELSE 0 END AS has_timeline
         FROM matches m
         LEFT JOIN match_timelines t ON t.match_id = m.match_id
         ORDER BY m.game_creation DESC
         LIMIT ?1 OFFSET ?2",
    )?;
    let rows = stmt
        .query_map(params![limit as i64, offset as i64], |r| {
            Ok(StoredMatchSummary {
                match_id: r.get(0)?,
                queue_id: r.get(1)?,
                patch: r.get(2)?,
                game_creation: r.get(3)?,
                duration_sec: r.get(4)?,
                summary_json: r.get(5)?,
                has_timeline: r.get::<_, i64>(6)? == 1,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn upsert_friend(conn: &Connection, entry: &FriendEntry) -> Result<(), UserDbError> {
    let roles_json = serde_json::to_string(&entry.preferred_roles)?;
    conn.execute(
        "INSERT INTO friends_roster (riot_id, puuid, region, preferred_roles_json, cached_pool_json, last_synced)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(riot_id) DO UPDATE SET
            puuid = COALESCE(excluded.puuid, friends_roster.puuid),
            region = excluded.region,
            preferred_roles_json = excluded.preferred_roles_json,
            cached_pool_json = excluded.cached_pool_json,
            last_synced = COALESCE(excluded.last_synced, friends_roster.last_synced)",
        params![
            entry.riot_id,
            entry.puuid,
            entry.region,
            roles_json,
            entry.cached_pool_json,
            entry.last_synced,
        ],
    )?;
    Ok(())
}

pub fn delete_friend(conn: &Connection, riot_id: &str) -> Result<bool, UserDbError> {
    let changed = conn.execute("DELETE FROM friends_roster WHERE riot_id = ?1", [riot_id])?;
    Ok(changed > 0)
}

pub fn list_friends(conn: &Connection) -> Result<Vec<FriendEntry>, UserDbError> {
    let mut stmt = conn.prepare(
        "SELECT riot_id, puuid, region, preferred_roles_json, cached_pool_json, last_synced
         FROM friends_roster
         ORDER BY riot_id ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let roles_raw: String = r.get(3)?;
            let preferred_roles: Vec<String> =
                serde_json::from_str(&roles_raw).unwrap_or_default();
            Ok(FriendEntry {
                riot_id: r.get(0)?,
                puuid: r.get(1)?,
                region: r.get(2)?,
                preferred_roles,
                cached_pool_json: r.get(4)?,
                last_synced: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem_db() -> Connection {
        let conn = Connection::open_in_memory().expect("open in-memory db");
        init_user_db(&conn).expect("init schema");
        conn
    }

    #[test]
    fn init_user_db_is_idempotent() {
        let conn = mem_db();
        init_user_db(&conn).expect("second init");
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN (
                    'settings','friends_roster','summoner_profiles','champion_mastery_cache',
                    'matches','match_timelines','post_game_reports','draft_history'
                )",
                [],
                |r| r.get(0),
            )
            .expect("count tables");
        assert_eq!(count, 8);
    }

    #[test]
    fn immutable_match_insert_never_overwrites() {
        let conn = mem_db();
        let inserted =
            insert_match_immutable(&conn, "LA1_1", 420, "16.1", 1000, 1800, r#"{"win":true}"#)
                .expect("first insert");
        let second =
            insert_match_immutable(&conn, "LA1_1", 420, "16.1", 1000, 1800, r#"{"win":false}"#)
                .expect("duplicate insert");
        assert!(inserted);
        assert!(!second);
        let rows = list_recent_matches(&conn, 10, 0).expect("list");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].summary_json, r#"{"win":true}"#);
        assert!(!rows[0].has_timeline);
        insert_match_timeline(&conn, "LA1_1", "{}").expect("timeline insert");
        let rows2 = list_recent_matches(&conn, 10, 0).expect("list after tl");
        assert!(rows2[0].has_timeline);
    }

    #[test]
    fn mastery_upsert_orders_by_points_desc() {
        let conn = mem_db();
        upsert_masteries(
            &conn,
            &[
                MasteryRecord {
                    puuid: "p1".into(),
                    champ_id: 103,
                    mastery_level: 7,
                    mastery_points: 50_000,
                    last_play_time: 1,
                },
                MasteryRecord {
                    puuid: "p1".into(),
                    champ_id: 61,
                    mastery_level: 10,
                    mastery_points: 180_000,
                    last_play_time: 2,
                },
            ],
        )
        .expect("upsert masteries");
        let top = list_top_masteries(&conn, "p1", 5).expect("list top");
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].champ_id, 61);
        assert_eq!(top[1].champ_id, 103);
    }

    #[test]
    fn friends_roster_crud_roundtrip() {
        let conn = mem_db();
        upsert_friend(
            &conn,
            &FriendEntry {
                riot_id: "Amigo#LAN".into(),
                puuid: Some("fp1".into()),
                region: "LA1".into(),
                preferred_roles: vec!["JUNGLE".into(), "TOP".into()],
                cached_pool_json: "[]".into(),
                last_synced: Some(now_iso()),
            },
        )
        .expect("upsert friend");
        let friends = list_friends(&conn).expect("list");
        assert_eq!(friends.len(), 1);
        assert_eq!(friends[0].preferred_roles, vec!["JUNGLE", "TOP"]);
        assert!(delete_friend(&conn, "Amigo#LAN").expect("delete"));
        assert!(list_friends(&conn).expect("list empty").is_empty());
    }
}
