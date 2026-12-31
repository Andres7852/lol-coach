pub mod account_link;
pub mod build_engine;
pub mod draft_engine;
pub mod gemini_client;
pub mod keyring_store;
pub mod lcu;
pub mod postgame;
pub mod riot_api;
pub mod snapshot_sync;
pub mod sync_service;
pub mod team_optimizer;
pub mod user_db;

use crate::account_link::{
    is_raw_lcu_uuid, resolve_active_account, ActiveAccountState, SavedAccountRef,
};
use crate::build_engine::{recommend_build, DynamicBuildRecommendation};
use crate::draft_engine::{recommend_draft, DraftCandidate, DraftInput, ScoringWeights};
use crate::gemini_client::generate_coaching_text;
use crate::postgame::{analyze_match, PostGameReport};
use crate::team_optimizer::{optimize_premade_picks, PremadeSlot, TeamDraftPlan};
use crate::keyring_store::{OsKeyringStore, SecretStore, KEY_GEMINI_API, KEY_RIOT_API};
use crate::lcu::{
    default_lockfile_paths, discover_lockfile, GameflowPhase, LcuClient, LcuSummoner,
    RuneImportOutcome, RunePagePayload, SanitizedChampSelect,
};
use crate::riot_api::RiotApiClient;
use crate::snapshot_sync::{read_local_snapshot_meta, sync_snapshot_if_newer, SnapshotMeta, SyncStatus};
use crate::sync_service::{
    sync_friend_pool, sync_profile_and_matches, SyncSummary, DEFAULT_EAGER_TIMELINE_COUNT,
    DEFAULT_INITIAL_MATCH_COUNT,
};
use crate::user_db::{
    delete_friend, get_profile, list_friends, list_recent_matches, list_top_masteries,
    load_settings, open_user_db, save_settings, upsert_friend, AppSettings, FriendEntry,
    MasteryRecord, StoredMatchSummary, SummonerProfile,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub db: Arc<Mutex<Connection>>,
    pub snapshot_lock: Arc<RwLock<()>>,
    pub data_dir: PathBuf,
    pub secrets: Arc<dyn SecretStore>,
    pub external_http: reqwest::Client,
    pub download_http: reqwest::Client,
    pub catalog_cache: Arc<Mutex<Option<Vec<ChampionCatalogEntry>>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionCatalogEntry {
    pub champ_id: i64,
    pub key_name: String,
    pub name: String,
    pub title: String,
    pub damage_hint: String,
    pub icon_url: String,
    pub splash_url: String,
    pub loading_url: String,
}

#[derive(Debug, Serialize)]
pub struct BootstrapPayload {
    pub settings: AppSettings,
    pub has_riot_key: bool,
    pub has_gemini_key: bool,
    pub snapshot_meta: Option<SnapshotMeta>,
    pub account_state: ActiveAccountState,
    pub profile: Option<SummonerProfile>,
    pub top_masteries: Vec<MasteryRecord>,
    pub recent_matches: Vec<StoredMatchSummary>,
    pub friends: Vec<FriendEntry>,
    pub gameflow_phase: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct SyncProgressEvent {
    current: usize,
    total: usize,
    match_id: String,
}

async fn probe_lcu_summoner() -> Option<(LcuSummoner, GameflowPhase)> {
    let info = discover_lockfile(&default_lockfile_paths())?;
    let client = LcuClient::new(info).ok()?;
    let summoner = client.get_current_summoner().await.ok()?;
    let phase = client.get_gameflow_phase().await.unwrap_or(GameflowPhase::None);
    Some((summoner, phase))
}

async fn ensure_api_encrypted_puuid(
    state: &AppState,
    riot: &RiotApiClient,
    region: &str,
    riot_id: &str,
    candidate_puuid: Option<&str>,
    force_refresh: bool,
) -> Result<String, String> {
    if !force_refresh {
        if let Some(p) = candidate_puuid {
            if !p.is_empty() && !is_raw_lcu_uuid(p) {
                return Ok(p.to_string());
            }
        }
    }
    let account = riot
        .account_by_riot_id(region, riot_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No se encontró el Riot ID '{riot_id}' en Riot API."))?;
    let canonical_id = format!("{}#{}", account.game_name, account.tag_line);
    {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let mut settings = load_settings(&conn).map_err(|e| e.to_string())?;
        settings.saved_riot_id = Some(canonical_id);
        settings.saved_puuid = Some(account.puuid.clone());
        settings.onboarding_done = true;
        save_settings(&conn, &settings).map_err(|e| e.to_string())?;
    }
    Ok(account.puuid)
}

#[tauri::command]
async fn get_bootstrap(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let (settings, saved_ref) = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let s = load_settings(&conn).map_err(|e| e.to_string())?;
        let r = s.saved_riot_id.as_ref().map(|rid| SavedAccountRef {
            puuid: s.saved_puuid.clone().unwrap_or_default(),
            riot_id: rid.clone(),
            region: s.region.clone(),
        });
        (s, r)
    };

    let lcu_probe = probe_lcu_summoner().await;
    let phase = lcu_probe
        .as_ref()
        .map(|(_, p)| format!("{p:?}"))
        .unwrap_or_else(|| "Offline".to_string());
    let lcu_summoner = lcu_probe.map(|(s, _)| s);
    let account_state = resolve_active_account(lcu_summoner, saved_ref);

    let active_puuid = match &account_state {
        ActiveAccountState::VerifiedLcu { puuid, .. } => Some(puuid.clone()),
        ActiveAccountState::LinkedRiotId { puuid, .. } => Some(puuid.clone()),
        ActiveAccountState::Mismatch { saved, .. } => Some(saved.puuid.clone()),
        ActiveAccountState::Unlinked => None,
    };

    let (profile, top_masteries, recent_matches, friends) = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let prof = match &active_puuid {
            Some(p) => get_profile(&conn, p).map_err(|e| e.to_string())?,
            None => None,
        };
        let mast = match &active_puuid {
            Some(p) => list_top_masteries(&conn, p, 12).map_err(|e| e.to_string())?,
            None => Vec::new(),
        };
        let matches = list_recent_matches(&conn, 30, 0).map_err(|e| e.to_string())?;
        let fr = list_friends(&conn).map_err(|e| e.to_string())?;
        (prof, mast, matches, fr)
    };

    let snapshot_meta = read_local_snapshot_meta(&state.data_dir.join("snapshot.db"))
        .ok()
        .flatten();

    let has_riot_key = state
        .secrets
        .get_secret(KEY_RIOT_API)
        .ok()
        .flatten()
        .is_some();
    let has_gemini_key = state
        .secrets
        .get_secret(KEY_GEMINI_API)
        .ok()
        .flatten()
        .is_some();

    Ok(BootstrapPayload {
        settings,
        has_riot_key,
        has_gemini_key,
        snapshot_meta,
        account_state,
        profile,
        top_masteries,
        recent_matches,
        friends,
        gameflow_phase: phase,
    })
}

#[tauri::command]
fn save_api_keys(
    state: State<'_, AppState>,
    riot_key: Option<String>,
    gemini_key: Option<String>,
) -> Result<(), String> {
    if let Some(rk) = riot_key {
        state
            .secrets
            .set_secret(KEY_RIOT_API, &rk)
            .map_err(|e| e.to_string())?;
    }
    if let Some(gk) = gemini_key {
        state
            .secrets
            .set_secret(KEY_GEMINI_API, &gk)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn update_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    crate::riot_api::platform_to_routing(&settings.region).map_err(|e| e.to_string())?;
    if !settings.snapshot_manifest_url.starts_with("https://") {
        return Err("La URL de manifest.json debe usar https://".to_string());
    }
    let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
    save_settings(&conn, &settings).map_err(|e| e.to_string())
}

#[tauri::command]
async fn link_account_by_riot_id(
    state: State<'_, AppState>,
    region: String,
    riot_id: String,
) -> Result<ActiveAccountState, String> {
    let riot_key = state
        .secrets
        .get_secret(KEY_RIOT_API)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Primero guarda tu Riot Personal API Key.".to_string())?;

    let client = RiotApiClient::new(riot_key, state.external_http.clone())
        .map_err(|e| e.to_string())?;
    let account = client
        .account_by_riot_id(&region, &riot_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No se encontró ese Riot ID.".to_string())?;

    let canonical_id = format!("{}#{}", account.game_name, account.tag_line);
    {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let mut settings = load_settings(&conn).map_err(|e| e.to_string())?;
        settings.region = region.to_ascii_uppercase();
        settings.saved_riot_id = Some(canonical_id.clone());
        settings.saved_puuid = Some(account.puuid.clone());
        settings.onboarding_done = true;
        save_settings(&conn, &settings).map_err(|e| e.to_string())?;
    }

    let lcu = probe_lcu_summoner().await.map(|(s, _)| s);
    Ok(resolve_active_account(
        lcu,
        Some(SavedAccountRef {
            puuid: account.puuid,
            riot_id: canonical_id,
            region: region.to_ascii_uppercase(),
        }),
    ))
}

#[tauri::command]
async fn accept_lcu_account(state: State<'_, AppState>, region: String) -> Result<ActiveAccountState, String> {
    crate::riot_api::platform_to_routing(&region).map_err(|e| e.to_string())?;
    let (live, _) = probe_lcu_summoner()
        .await
        .ok_or_else(|| "Abre el cliente de League of Legends primero.".to_string())?;
    let canonical_id = live.riot_id();

    // Resolve the Riot-API-encrypted PUUID immediately when a Riot key is present;
    // never persist a raw LCU UUID as saved_puuid because Match-V5/League-V4 reject it.
    let api_puuid = match state.secrets.get_secret(KEY_RIOT_API).ok().flatten() {
        Some(key) => {
            if let Ok(client) = RiotApiClient::new(key, state.external_http.clone()) {
                client
                    .account_by_riot_id(&region, &canonical_id)
                    .await
                    .ok()
                    .flatten()
                    .map(|acc| acc.puuid)
            } else {
                None
            }
        }
        None => None,
    };

    {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let mut settings = load_settings(&conn).map_err(|e| e.to_string())?;
        settings.region = region.to_ascii_uppercase();
        settings.saved_riot_id = Some(canonical_id.clone());
        settings.saved_puuid = api_puuid.clone();
        settings.onboarding_done = true;
        save_settings(&conn, &settings).map_err(|e| e.to_string())?;
    }
    Ok(ActiveAccountState::VerifiedLcu {
        puuid: api_puuid.unwrap_or_else(|| live.puuid.clone()),
        riot_id: canonical_id,
        profile_icon_id: live.profile_icon_id,
        summoner_level: live.summoner_level,
    })
}

#[tauri::command]
async fn sync_active_history(
    app: AppHandle,
    state: State<'_, AppState>,
    start: Option<usize>,
    count: Option<usize>,
) -> Result<SyncSummary, String> {
    let riot_key = state
        .secrets
        .get_secret(KEY_RIOT_API)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Configura tu Riot Personal API Key antes de sincronizar.".to_string())?;
    let settings = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        load_settings(&conn).map_err(|e| e.to_string())?
    };

    let lcu = probe_lcu_summoner().await.map(|(s, _)| s);
    let saved = settings.saved_riot_id.as_ref().map(|r| SavedAccountRef {
        puuid: settings.saved_puuid.clone().unwrap_or_default(),
        riot_id: r.clone(),
        region: settings.region.clone(),
    });
    let (candidate_puuid, riot_id, source, icon_id, level) = match resolve_active_account(lcu, saved) {
        ActiveAccountState::VerifiedLcu {
            puuid,
            riot_id,
            profile_icon_id,
            summoner_level,
        } => (Some(puuid), riot_id, "lcu".to_string(), profile_icon_id, summoner_level),
        ActiveAccountState::LinkedRiotId { puuid, riot_id, .. } => {
            (Some(puuid), riot_id, "riot_id".to_string(), 0, 0)
        }
        ActiveAccountState::Mismatch { saved, .. } => {
            (Some(saved.puuid), saved.riot_id, "riot_id".to_string(), 0, 0)
        }
        ActiveAccountState::Unlinked => {
            return Err("Vincula tu cuenta por Cliente LoL o Riot ID primero.".to_string());
        }
    };

    let riot = RiotApiClient::new(riot_key, state.external_http.clone())
        .map_err(|e| e.to_string())?;
    let mut api_puuid = ensure_api_encrypted_puuid(
        &state,
        &riot,
        &settings.region,
        &riot_id,
        candidate_puuid.as_deref(),
        false,
    )
    .await?;

    let offset = start.unwrap_or(0);
    let batch = count.unwrap_or(DEFAULT_INITIAL_MATCH_COUNT);
    let tl_depth = if offset == 0 { DEFAULT_EAGER_TIMELINE_COUNT } else { 0 };

    let result = sync_profile_and_matches(
        &state.db,
        &riot,
        &api_puuid,
        &riot_id,
        &settings.region,
        &source,
        icon_id,
        level,
        offset,
        batch,
        tl_depth,
        |current, total, match_id| {
            let _ = app.emit(
                "sync-progress",
                SyncProgressEvent {
                    current,
                    total,
                    match_id: match_id.to_string(),
                },
            );
        },
    )
    .await;

    // If the user rotated their Riot API key, the cached encrypted PUUID fails to decrypt (HTTP 400).
    // Automatically re-resolve via account-v1 once and retry seamlessly.
    match result {
        Ok(summary) => Ok(summary),
        Err(e) if e.to_string().contains("Exception decrypting") => {
            api_puuid = ensure_api_encrypted_puuid(
                &state,
                &riot,
                &settings.region,
                &riot_id,
                None,
                true,
            )
            .await?;
            sync_profile_and_matches(
                &state.db,
                &riot,
                &api_puuid,
                &riot_id,
                &settings.region,
                &source,
                icon_id,
                level,
                offset,
                batch,
                tl_depth,
                |current, total, match_id| {
                    let _ = app.emit(
                        "sync-progress",
                        SyncProgressEvent {
                            current,
                            total,
                            match_id: match_id.to_string(),
                        },
                    );
                },
            )
            .await
            .map_err(|err| err.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
async fn trigger_snapshot_sync(state: State<'_, AppState>) -> Result<SyncStatus, String> {
    let manifest_url = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        load_settings(&conn)
            .map_err(|e| e.to_string())?
            .snapshot_manifest_url
    };
    let _guard = state.snapshot_lock.write().await;
    Ok(sync_snapshot_if_newer(&manifest_url, &state.data_dir, &state.download_http).await)
}

#[tauri::command]
async fn get_live_champ_select(
    state: State<'_, AppState>,
) -> Result<Option<SanitizedChampSelect>, String> {
    let Some(info) = discover_lockfile(&default_lockfile_paths()) else {
        return Ok(None);
    };
    let roster: HashSet<String> = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        list_friends(&conn)
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|f| f.riot_id.to_ascii_lowercase())
            .collect()
    };
    let client = LcuClient::new(info).map_err(|e| e.to_string())?;
    client
        .get_champ_select_session(&roster)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn import_lolcoach_runes(payload: RunePagePayload) -> Result<RuneImportOutcome, String> {
    let info = discover_lockfile(&default_lockfile_paths())
        .ok_or_else(|| "Abre el cliente de League of Legends para importar runas.".to_string())?;
    let client = LcuClient::new(info).map_err(|e| e.to_string())?;
    client.import_rune_page(&payload).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn save_friend(state: State<'_, AppState>, entry: FriendEntry) -> Result<Vec<FriendEntry>, String> {
    let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
    upsert_friend(&conn, &entry).map_err(|e| e.to_string())?;
    list_friends(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
fn remove_friend(state: State<'_, AppState>, riot_id: String) -> Result<Vec<FriendEntry>, String> {
    let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
    delete_friend(&conn, &riot_id).map_err(|e| e.to_string())?;
    list_friends(&conn).map_err(|e| e.to_string())
}

#[tauri::command]
async fn sync_friend_champion_pool(
    state: State<'_, AppState>,
    riot_id: String,
    region: String,
    preferred_roles: Vec<String>,
) -> Result<FriendEntry, String> {
    let riot_key = state
        .secrets
        .get_secret(KEY_RIOT_API)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Configura tu Riot Personal API Key primero.".to_string())?;
    let riot = RiotApiClient::new(riot_key, state.external_http.clone())
        .map_err(|e| e.to_string())?;
    sync_friend_pool(&state.db, &riot, &riot_id, &region, preferred_roles)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_matches_page(
    state: State<'_, AppState>,
    limit: usize,
    offset: usize,
) -> Result<Vec<StoredMatchSummary>, String> {
    let safe_limit = limit.min(200);
    let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
    list_recent_matches(&conn, safe_limit, offset).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_draft_recommendations(
    state: State<'_, AppState>,
    target_role: String,
    ally_picks: Vec<(i64, String)>,
    enemy_picks: Vec<(i64, String)>,
    banned_ids: Vec<i64>,
) -> Result<Vec<DraftCandidate>, String> {
    let _snap_guard = state.snapshot_lock.read().await;
    let snap_path = state.data_dir.join("snapshot.db");
    let snap = Connection::open_with_flags(
        &snap_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "Descarga un snapshot primero desde Ajustes.".to_string())?;
    let patch = read_local_snapshot_meta(&snap_path)
        .ok()
        .flatten()
        .map(|m| m.patch)
        .unwrap_or_else(|| "16.1".to_string());

    let personal_mastery = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let settings = load_settings(&conn).map_err(|e| e.to_string())?;
        match settings.saved_puuid {
            Some(puuid) => list_top_masteries(&conn, &puuid, 50)
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|m| (m.champ_id, (m.mastery_level, m.mastery_points, m.last_play_time)))
                .collect(),
            None => std::collections::HashMap::new(),
        }
    };

    let input = DraftInput {
        target_role,
        patch,
        ally_picks,
        enemy_picks,
        banned_ids,
        personal_mastery,
        personal_wr: std::collections::HashMap::new(),
        weights: ScoringWeights::default(),
        limit: 8,
    };
    Ok(recommend_draft(&snap, &input))
}

#[tauri::command]
async fn get_premade_team_plans(
    state: State<'_, AppState>,
    friends: Vec<PremadeSlot>,
    fixed_allies: Vec<(i64, String)>,
    enemies: Vec<(i64, String)>,
    banned_ids: Vec<i64>,
) -> Result<Vec<TeamDraftPlan>, String> {
    let _snap_guard = state.snapshot_lock.read().await;
    let snap_path = state.data_dir.join("snapshot.db");
    let snap = Connection::open_with_flags(
        &snap_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "Descarga un snapshot primero desde Ajustes.".to_string())?;
    let patch = read_local_snapshot_meta(&snap_path)
        .ok()
        .flatten()
        .map(|m| m.patch)
        .unwrap_or_else(|| "16.1".to_string());
    Ok(optimize_premade_picks(
        &snap,
        &patch,
        &friends,
        &fixed_allies,
        &enemies,
        &banned_ids,
        3,
    ))
}

#[tauri::command]
async fn get_dynamic_build(
    state: State<'_, AppState>,
    champ_id: i64,
    role: String,
    lane_enemy_id: Option<i64>,
    enemy_team_ids: Vec<i64>,
) -> Result<Option<DynamicBuildRecommendation>, String> {
    let _snap_guard = state.snapshot_lock.read().await;
    let snap_path = state.data_dir.join("snapshot.db");
    let snap = Connection::open_with_flags(
        &snap_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| "Descarga un snapshot primero desde Ajustes.".to_string())?;
    let patch = read_local_snapshot_meta(&snap_path)
        .ok()
        .flatten()
        .map(|m| m.patch)
        .unwrap_or_else(|| "16.1".to_string());
    Ok(recommend_build(
        &snap,
        &patch,
        champ_id,
        &role,
        lane_enemy_id,
        &enemy_team_ids,
        15,
    ))
}

#[tauri::command]
async fn ask_gemini_coach(
    state: State<'_, AppState>,
    mode: String,
    compact_json: serde_json::Value,
    match_id: Option<String>,
) -> Result<String, String> {
    let (model, puuid, cached_md) = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let s = load_settings(&conn).map_err(|e| e.to_string())?;
        let cached = if mode == "postgame" {
            if let (Some(mid), Some(p)) = (&match_id, &s.saved_puuid) {
                conn.query_row(
                    "SELECT llm_coaching_md FROM post_game_reports WHERE match_id = ?1 AND puuid = ?2",
                    rusqlite::params![mid, p],
                    |r| r.get::<_, Option<String>>(0),
                )
                .ok()
                .flatten()
            } else {
                None
            }
        } else {
            None
        };
        (s.gemini_model, s.saved_puuid, cached)
    };

    if let Some(md) = cached_md {
        if !md.trim().is_empty() {
            return Ok(md);
        }
    }

    let api_key = state
        .secrets
        .get_secret(KEY_GEMINI_API)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Configura tu Gemini API Key en Ajustes para usar explicaciones IA.".to_string())?;

    let (text, used_model) = generate_coaching_text(&state.external_http, &api_key, &model, &mode, &compact_json)
        .await
        .map_err(|e| e.to_string())?;

    if used_model != model {
        if let Ok(conn) = state.db.lock() {
            if let Ok(mut s) = load_settings(&conn) {
                s.gemini_model = used_model;
                let _ = save_settings(&conn, &s);
            }
        }
    }

    if mode == "postgame" {
        if let (Some(mid), Some(p)) = (match_id, puuid) {
            let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
            conn.execute(
                "UPDATE post_game_reports SET llm_coaching_md = ?1 WHERE match_id = ?2 AND puuid = ?3",
                rusqlite::params![text, mid, p],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(text)
}

#[tauri::command]
async fn analyze_cached_match(
    state: State<'_, AppState>,
    match_id: String,
    benchmark_region_group: Option<String>,
    benchmark_elo_tier: Option<String>,
) -> Result<PostGameReport, String> {
    let riot_key = state
        .secrets
        .get_secret(KEY_RIOT_API)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Configura tu Riot Personal API Key primero.".to_string())?;
    let (region, puuid, cached_tl_raw) = {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let s = load_settings(&conn).map_err(|e| e.to_string())?;
        let p = s
            .saved_puuid
            .ok_or_else(|| "Vincula tu cuenta primero.".to_string())?;
        let tl_raw: Option<String> = conn
            .query_row(
                "SELECT timeline_json FROM match_timelines WHERE match_id = ?1",
                [&match_id],
                |r| r.get(0),
            )
            .ok();
        (s.region, p, tl_raw)
    };
    let riot = RiotApiClient::new(riot_key, state.external_http.clone())
        .map_err(|e| e.to_string())?;
    let match_json = riot
        .match_by_id(&region, &match_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No se encontró la partida en Match-V5.".to_string())?;

    let tl_json = match cached_tl_raw {
        Some(raw) => serde_json::from_str::<serde_json::Value>(&raw).ok(),
        None => {
            let fetched = riot
                .match_timeline_by_id(&region, &match_id)
                .await
                .ok()
                .flatten();
            if let Some(ref tl) = fetched {
                let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
                crate::user_db::insert_match_timeline(&conn, &match_id, &tl.to_string())
                    .map_err(|e| e.to_string())?;
            }
            fetched
        }
    };

    let _snap_guard = state.snapshot_lock.read().await;
    let snap_path = state.data_dir.join("snapshot.db");
    let snap = Connection::open_with_flags(
        &snap_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok();
    let rgroup = benchmark_region_group.unwrap_or_else(|| region.clone());
    let etier = benchmark_elo_tier.unwrap_or_else(|| "GOLD".to_string());

    let report = analyze_match(
        &match_json,
        tl_json.as_ref(),
        &puuid,
        snap.as_ref(),
        &rgroup,
        &etier,
    )
    .ok_or_else(|| "No se pudo analizar la partida.".to_string())?;

    {
        let conn = state.db.lock().map_err(|_| "DB lock poisoned".to_string())?;
        let metrics_json = serde_json::to_string(&report).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO post_game_reports (match_id, puuid, deterministic_metrics_json, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(match_id, puuid) DO UPDATE SET
                deterministic_metrics_json = excluded.deterministic_metrics_json,
                created_at = excluded.created_at",
            rusqlite::params![match_id, puuid, metrics_json, crate::user_db::now_iso()],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(report)
}

fn build_ddragon_urls(version: &str, key_name: &str) -> (String, String, String) {
    let icon = format!("https://ddragon.leagueoflegends.com/cdn/{version}/img/champion/{key_name}.png");
    let splash = format!("https://ddragon.leagueoflegends.com/cdn/img/champion/splash/{key_name}_0.jpg");
    let loading = format!("https://ddragon.leagueoflegends.com/cdn/img/champion/loading/{key_name}_0.jpg");
    (icon, splash, loading)
}

fn read_catalog_from_snapshot(snap_path: &std::path::Path) -> Option<Vec<ChampionCatalogEntry>> {
    if !snap_path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(
        snap_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let mut stmt = conn
        .prepare("SELECT champ_id, key_name, name, title, damage_hint, icon_url FROM champions ORDER BY name ASC")
        .ok()?;
    let rows = stmt
        .query_map([], |r| {
            let key_name: String = r.get(1)?;
            let icon_url: String = r.get(5)?;
            let (_, splash_url, loading_url) = build_ddragon_urls("latest", &key_name);
            Ok(ChampionCatalogEntry {
                champ_id: r.get(0)?,
                key_name,
                name: r.get(2)?,
                title: r.get(3)?,
                damage_hint: r.get(4)?,
                icon_url,
                splash_url,
                loading_url,
            })
        })
        .ok()?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();
    if rows.is_empty() {
        None
    } else {
        Some(rows)
    }
}

async fn fetch_catalog_from_ddragon(http: &reqwest::Client) -> Result<Vec<ChampionCatalogEntry>, String> {
    let versions: Vec<String> = http
        .get("https://ddragon.leagueoflegends.com/api/versions.json")
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let version = versions
        .first()
        .cloned()
        .ok_or_else(|| "Data Dragon no devolvió versiones.".to_string())?;
    let raw: serde_json::Value = http
        .get(format!(
            "https://ddragon.leagueoflegends.com/cdn/{version}/data/es_MX/champion.json"
        ))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let data = raw
        .get("data")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "Formato inesperado de champion.json".to_string())?;

    let mut out = Vec::with_capacity(data.len());
    for entry in data.values() {
        let Some(champ_id) = entry
            .get("key")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        let key_name = entry
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if key_name.is_empty() {
            continue;
        }
        let attack = entry
            .get("info")
            .and_then(|i| i.get("attack"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let magic = entry
            .get("info")
            .and_then(|i| i.get("magic"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let damage_hint = if attack >= 6 && magic >= 6 {
            "HYBRID"
        } else if magic > attack {
            "AP"
        } else {
            "AD"
        };
        let (icon_url, splash_url, loading_url) = build_ddragon_urls(&version, &key_name);
        out.push(ChampionCatalogEntry {
            champ_id,
            key_name,
            name: entry
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            title: entry
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            damage_hint: damage_hint.to_string(),
            icon_url,
            splash_url,
            loading_url,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[tauri::command]
async fn get_champion_catalog(
    state: State<'_, AppState>,
) -> Result<Vec<ChampionCatalogEntry>, String> {
    {
        let _guard = state.snapshot_lock.read().await;
        if let Some(entries) = read_catalog_from_snapshot(&state.data_dir.join("snapshot.db")) {
            if let Ok(mut cache) = state.catalog_cache.lock() {
                *cache = Some(entries.clone());
            }
            return Ok(entries);
        }
    }
    if let Ok(cache) = state.catalog_cache.lock() {
        if let Some(ref entries) = *cache {
            return Ok(entries.clone());
        }
    }
    let fetched = fetch_catalog_from_ddragon(&state.external_http).await?;
    if let Ok(mut cache) = state.catalog_cache.lock() {
        *cache = Some(fetched.clone());
    }
    Ok(fetched)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("resolve app data dir");
            let conn = open_user_db(&data_dir.join("user.db")).expect("open user.db");
            let external_http = reqwest::Client::builder()
                .https_only(true)
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .expect("build external https client");
            let download_http = reqwest::Client::builder()
                .https_only(true)
                .timeout(std::time::Duration::from_secs(45))
                .build()
                .expect("build snapshot download client");

            app.manage(AppState {
                db: Arc::new(Mutex::new(conn)),
                snapshot_lock: Arc::new(RwLock::new(())),
                data_dir,
                secrets: Arc::new(OsKeyringStore),
                external_http,
                download_http,
                catalog_cache: Arc::new(Mutex::new(None)),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap,
            save_api_keys,
            update_settings,
            link_account_by_riot_id,
            accept_lcu_account,
            sync_active_history,
            trigger_snapshot_sync,
            get_live_champ_select,
            import_lolcoach_runes,
            save_friend,
            remove_friend,
            sync_friend_champion_pool,
            list_matches_page,
            get_draft_recommendations,
            get_premade_team_plans,
            get_dynamic_build,
            ask_gemini_coach,
            analyze_cached_match,
            get_champion_catalog,
        ])
        .run(tauri::generate_context!())
        .expect("error running LoL AI Coach desktop app");
}
