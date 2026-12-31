use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const DEDICATED_RUNE_PAGE_NAME: &str = "LoLCoach";
pub const DEDICATED_ITEM_SET_UID: &str = "LOL_LOLCOACH_ACTIVE";
pub const FLASH_SPELL_ID: i64 = 4;

/// Orders summoner spells according to the user's preferred Flash slot (`"D"` = spell1, `"F"` = spell2).
pub fn order_summoner_spells(spell_a: i64, spell_b: i64, flash_key: &str) -> (i64, i64) {
    let want_flash_first = flash_key.eq_ignore_ascii_case("D");
    if spell_a == FLASH_SPELL_ID {
        if want_flash_first { (spell_a, spell_b) } else { (spell_b, spell_a) }
    } else if spell_b == FLASH_SPELL_ID {
        if want_flash_first { (spell_b, spell_a) } else { (spell_a, spell_b) }
    } else {
        (spell_a, spell_b)
    }
}

#[derive(Debug, Error)]
pub enum LcuError {
    #[error("Invalid LCU lockfile format")]
    InvalidLockfile,
    #[error("League Client is not running")]
    NotRunning,
    #[error("HTTP error calling local LCU: {0}")]
    Http(String),
    #[error("Unexpected LCU response (HTTP {0})")]
    Status(u16),
    #[error("LCU rechazó la petición (HTTP {status}): {detail}")]
    StatusDetail { status: u16, detail: String },
    #[error("No hay espacios libres para crear la página de runas 'LoLCoach'. Libera 1 espacio en el cliente de LoL.")]
    RuneSlotsFull,
    #[error("Runas incompletas: se esperaban 9 runas válidas, se recibieron {0}.")]
    InvalidRunes(usize),
}

#[derive(Clone, PartialEq, Eq)]
pub struct LockfileInfo {
    pub process_name: String,
    pub pid: u32,
    pub port: u16,
    pub password: String,
    pub protocol: String,
}

impl std::fmt::Debug for LockfileInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LockfileInfo")
            .field("process_name", &self.process_name)
            .field("pid", &self.pid)
            .field("port", &self.port)
            .field("password", &"[REDACTED]")
            .field("protocol", &self.protocol)
            .finish()
    }
}

impl LockfileInfo {
    pub fn auth_header(&self) -> String {
        format!("Basic {}", BASE64.encode(format!("riot:{}", self.password)))
    }

    pub fn base_url(&self) -> String {
        format!("https://127.0.0.1:{}", self.port)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LcuSummoner {
    pub puuid: String,
    #[serde(default)]
    pub summoner_id: i64,
    #[serde(default)]
    pub account_id: i64,
    pub game_name: String,
    pub tag_line: String,
    pub profile_icon_id: i64,
    pub summoner_level: i64,
}

impl LcuSummoner {
    pub fn riot_id(&self) -> String {
        if self.tag_line.is_empty() {
            self.game_name.clone()
        } else {
            format!("{}#{}", self.game_name, self.tag_line)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameflowPhase {
    None,
    Lobby,
    Matchmaking,
    ReadyCheck,
    ChampSelect,
    InProgress,
    WaitingForStats,
    PreEndOfGame,
    EndOfGame,
    Other(String),
}

impl GameflowPhase {
    pub fn from_raw(raw: &str) -> Self {
        match raw.trim() {
            "None" | "" => Self::None,
            "Lobby" => Self::Lobby,
            "Matchmaking" => Self::Matchmaking,
            "ReadyCheck" => Self::ReadyCheck,
            "ChampSelect" => Self::ChampSelect,
            "InProgress" => Self::InProgress,
            "WaitingForStats" => Self::WaitingForStats,
            "PreEndOfGame" => Self::PreEndOfGame,
            "EndOfGame" => Self::EndOfGame,
            other => Self::Other(other.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChampSelectSlot {
    pub cell_id: i64,
    pub champion_id: i64,
    pub assigned_position: String,
    pub label: String,
    pub is_local_player: bool,
    pub premade_riot_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SanitizedChampSelect {
    pub local_cell_id: i64,
    pub assigned_position: String,
    pub ally_bans: Vec<i64>,
    pub enemy_bans: Vec<i64>,
    pub my_team: Vec<ChampSelectSlot>,
    pub their_team: Vec<ChampSelectSlot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LobbyMember {
    pub puuid: String,
    pub riot_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunePagePayload {
    pub primary_style_id: i64,
    pub sub_style_id: i64,
    pub selected_perk_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuneImportOutcome {
    pub action: String,
    pub page_name: String,
    pub page_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemSetPayload {
    pub champ_id: i64,
    pub title: String,
    #[serde(default)]
    pub starting_items: Vec<i64>,
    pub core_items: Vec<i64>,
    #[serde(default)]
    pub alternate_items: Vec<i64>,
    #[serde(default)]
    pub potions_optionals: Vec<i64>,
    #[serde(default)]
    pub situational_items: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FullLoadoutOutcome {
    pub runes: Option<String>,
    pub spells: Option<String>,
    pub item_set: Option<String>,
    pub warnings: Vec<String>,
}

pub fn default_lockfile_paths() -> Vec<PathBuf> {
    vec![
        PathBuf::from(r"C:\Riot Games\League of Legends\lockfile"),
        PathBuf::from(r"D:\Riot Games\League of Legends\lockfile"),
        PathBuf::from(r"E:\Riot Games\League of Legends\lockfile"),
    ]
}

pub fn parse_lockfile(content: &str) -> Result<LockfileInfo, LcuError> {
    let trimmed = content.trim();
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() != 5 {
        return Err(LcuError::InvalidLockfile);
    }
    let pid = parts[1]
        .parse::<u32>()
        .map_err(|_| LcuError::InvalidLockfile)?;
    let port = parts[2]
        .parse::<u16>()
        .map_err(|_| LcuError::InvalidLockfile)?;
    if port == 0 || parts[3].is_empty() || parts[4] != "https" {
        return Err(LcuError::InvalidLockfile);
    }
    Ok(LockfileInfo {
        process_name: parts[0].to_string(),
        pid,
        port,
        password: parts[3].to_string(),
        protocol: parts[4].to_string(),
    })
}

pub fn discover_lockfile(candidate_paths: &[PathBuf]) -> Option<LockfileInfo> {
    for path in candidate_paths {
        if !path.is_file() {
            continue;
        }
        if let Ok(content) = read_lockfile_shared(path) {
            if let Ok(info) = parse_lockfile(&content) {
                return Some(info);
            }
        }
    }
    None
}

fn read_lockfile_shared(path: &Path) -> std::io::Result<String> {
    #[cfg(windows)]
    {
        use std::fs::OpenOptions;
        use std::io::Read;
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        let mut file = OpenOptions::new().read(true).share_mode(7).open(path)?;
        let mut buf = String::new();
        file.read_to_string(&mut buf)?;
        Ok(buf)
    }
    #[cfg(not(windows))]
    {
        std::fs::read_to_string(path)
    }
}

/// Sanitizes a raw `/lol-champ-select/v1/session` JSON payload.
/// Strictly preserves Ranked Solo/Duo anonymity: random allies are labeled `Aliado N`
/// and NEVER expose summoner/riot names or puuids. Only premade friends already present
/// in both the lobby party AND the user's saved roster may carry `premade_riot_id`.
pub fn sanitize_champ_select(
    raw: &serde_json::Value,
    premade_by_puuid: &std::collections::HashMap<String, String>,
    roster_riot_ids: &HashSet<String>,
) -> SanitizedChampSelect {
    let local_cell_id = raw
        .get("localPlayerCellId")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);

    let extract_bans = |key: &str| -> Vec<i64> {
        raw.get("bans")
            .and_then(|b| b.get(key))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_i64())
                    .filter(|&id| id > 0)
                    .collect()
            })
            .unwrap_or_default()
    };

    let mut assigned_position = String::new();
    let my_team = raw
        .get("myTeam")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(idx, slot)| {
                    let cell_id = slot.get("cellId").and_then(|v| v.as_i64()).unwrap_or(-1);
                    let champ_id = slot.get("championId").and_then(|v| v.as_i64()).unwrap_or(0);
                    let pos = slot
                        .get("assignedPosition")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_ascii_uppercase();
                    let is_local = local_cell_id >= 0 && cell_id == local_cell_id;
                    if is_local {
                        assigned_position = pos.clone();
                    }
                    let premade_riot_id = if is_local {
                        None
                    } else {
                        slot.get("puuid")
                            .and_then(|v| v.as_str())
                            .filter(|p| !p.is_empty())
                            .and_then(|puuid| premade_by_puuid.get(puuid))
                            .filter(|rid| roster_riot_ids.contains(&rid.to_ascii_lowercase()))
                            .cloned()
                    };
                    ChampSelectSlot {
                        cell_id,
                        champion_id: champ_id,
                        assigned_position: pos,
                        label: if is_local {
                            "Tú".to_string()
                        } else {
                            format!("Aliado {}", idx + 1)
                        },
                        is_local_player: is_local,
                        premade_riot_id,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let their_team = raw
        .get("theirTeam")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .enumerate()
                .map(|(idx, slot)| ChampSelectSlot {
                    cell_id: slot.get("cellId").and_then(|v| v.as_i64()).unwrap_or(-1),
                    champion_id: slot.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
                    assigned_position: slot
                        .get("assignedPosition")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_ascii_uppercase(),
                    label: format!("Rival {}", idx + 1),
                    is_local_player: false,
                    premade_riot_id: None,
                })
                .collect()
        })
        .unwrap_or_default();

    SanitizedChampSelect {
        local_cell_id,
        assigned_position,
        ally_bans: extract_bans("myTeamBans"),
        enemy_bans: extract_bans("theirTeamBans"),
        my_team,
        their_team,
    }
}

/// Decides how to upsert the single dedicated `LoLCoach` rune page without touching user pages.
pub fn plan_rune_page_upsert(existing_pages: &[serde_json::Value]) -> RuneUpsertPlan {
    for page in existing_pages {
        let name = page.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let is_editable = page.get("isEditable").and_then(|v| v.as_bool()).unwrap_or(false);
        if name == DEDICATED_RUNE_PAGE_NAME && is_editable {
            if let Some(id) = page.get("id").and_then(|v| v.as_i64()).filter(|&id| id > 0) {
                return RuneUpsertPlan::UpdateExisting { page_id: id };
            }
        }
    }
    RuneUpsertPlan::CreateNew
}

#[derive(Debug, PartialEq, Eq)]
pub enum RuneUpsertPlan {
    UpdateExisting { page_id: i64 },
    CreateNew,
}

/// Localhost-ONLY HTTP client for the League Client Update (LCU) API.
/// NEVER reuse this `reqwest::Client` for external hosts because it accepts Riot's
/// self-signed certificate strictly for `127.0.0.1:<port>`.
pub struct LcuClient {
    info: LockfileInfo,
    http: reqwest::Client,
}

impl LcuClient {
    pub fn new(info: LockfileInfo) -> Result<Self, LcuError> {
        let http = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .map_err(|e| LcuError::Http(e.to_string()))?;
        Ok(Self { info, http })
    }

    fn url(&self, path: &str) -> Result<String, LcuError> {
        if !path.starts_with('/') {
            return Err(LcuError::Http("LCU path must start with '/'".into()));
        }
        Ok(format!("{}{}", self.info.base_url(), path))
    }

    async fn get_json(&self, path: &str) -> Result<serde_json::Value, LcuError> {
        let resp = self
            .http
            .get(self.url(path)?)
            .header("Authorization", self.info.auth_header())
            .send()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))?;
        let status = resp.status().as_u16();
        if status == 404 {
            return Ok(serde_json::Value::Null);
        }
        if !resp.status().is_success() {
            return Err(LcuError::Status(status));
        }
        resp.json::<serde_json::Value>()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))
    }

    pub async fn get_current_summoner(&self) -> Result<LcuSummoner, LcuError> {
        let raw = self.get_json("/lol-summoner/v1/current-summoner").await?;
        let puuid = raw
            .get("puuid")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if puuid.is_empty() {
            return Err(LcuError::NotRunning);
        }
        Ok(LcuSummoner {
            puuid,
            summoner_id: raw
                .get("summonerId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            account_id: raw
                .get("accountId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            game_name: raw
                .get("gameName")
                .or_else(|| raw.get("displayName"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            tag_line: raw
                .get("tagLine")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            profile_icon_id: raw
                .get("profileIconId")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
            summoner_level: raw
                .get("summonerLevel")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
        })
    }

    pub async fn get_gameflow_phase(&self) -> Result<GameflowPhase, LcuError> {
        let raw = self.get_json("/lol-gameflow/v1/gameflow-phase").await?;
        Ok(GameflowPhase::from_raw(raw.as_str().unwrap_or("None")))
    }

    pub async fn get_lobby_premade_members(&self) -> Result<Vec<LobbyMember>, LcuError> {
        let raw = self.get_json("/lol-lobby/v2/lobby").await?;
        let members = raw
            .get("members")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|m| {
                        let puuid = m.get("puuid")?.as_str()?.to_string();
                        let gname = m
                            .get("gameName")
                            .or_else(|| m.get("summonerName"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let tag = m.get("tagLine").and_then(|v| v.as_str()).unwrap_or("");
                        if puuid.is_empty() || gname.is_empty() {
                            return None;
                        }
                        let riot_id = if tag.is_empty() {
                            gname.to_string()
                        } else {
                            format!("{gname}#{tag}")
                        };
                        Some(LobbyMember { puuid, riot_id })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(members)
    }

    pub async fn get_champ_select_session(
        &self,
        roster_riot_ids: &HashSet<String>,
    ) -> Result<Option<SanitizedChampSelect>, LcuError> {
        let raw = self.get_json("/lol-champ-select/v1/session").await?;
        if raw.is_null() {
            return Ok(None);
        }
        let premade_map = self
            .get_lobby_premade_members()
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|m| (m.puuid, m.riot_id))
            .collect();
        Ok(Some(sanitize_champ_select(&raw, &premade_map, roster_riot_ids)))
    }

    pub async fn import_rune_page(
        &self,
        payload: &RunePagePayload,
    ) -> Result<RuneImportOutcome, LcuError> {
        let valid_perks: Vec<i64> = payload
            .selected_perk_ids
            .iter()
            .copied()
            .filter(|&id| id > 0)
            .collect();
        if valid_perks.len() != 9 {
            return Err(LcuError::InvalidRunes(valid_perks.len()));
        }

        let raw = self.get_json("/lol-perks/v1/pages").await?;
        let pages = raw.as_array().cloned().unwrap_or_default();
        let body = serde_json::json!({
            "name": DEDICATED_RUNE_PAGE_NAME,
            "primaryStyleId": payload.primary_style_id,
            "subStyleId": payload.sub_style_id,
            "selectedPerkIds": valid_perks,
            "current": true,
            "isActive": true,
            "order": 0
        });

        let existing_id = match plan_rune_page_upsert(&pages) {
            RuneUpsertPlan::UpdateExisting { page_id } => Some(page_id),
            RuneUpsertPlan::CreateNew => None,
        };

        // First try PUT when our dedicated LoLCoach page already exists.
        if let Some(page_id) = existing_id {
            let put_resp = self
                .http
                .put(self.url(&format!("/lol-perks/v1/pages/{page_id}"))?)
                .header("Authorization", self.info.auth_header())
                .json(&body)
                .send()
                .await
                .map_err(|e| LcuError::Http(e.to_string()))?;
            if put_resp.status().is_success() {
                let _ = self
                    .http
                    .put(self.url("/lol-perks/v1/currentpage")?)
                    .header("Authorization", self.info.auth_header())
                    .json(&page_id)
                    .send()
                    .await;
                return Ok(RuneImportOutcome {
                    action: "updated".to_string(),
                    page_name: DEDICATED_RUNE_PAGE_NAME.to_string(),
                    page_id,
                });
            }
            // Fallback on newer clients where PUT is strict: delete only our LoLCoach page and recreate.
            let _ = self
                .http
                .delete(self.url(&format!("/lol-perks/v1/pages/{page_id}"))?)
                .header("Authorization", self.info.auth_header())
                .send()
                .await;
        }

        let resp = self
            .http
            .post(self.url("/lol-perks/v1/pages")?)
            .header("Authorization", self.info.auth_header())
            .json(&body)
            .send()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))?;
        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let detail = resp.text().await.unwrap_or_default();
            let lower = detail.to_ascii_lowercase();
            if lower.contains("max") || lower.contains("limit") || status == 409 {
                return Err(LcuError::RuneSlotsFull);
            }
            return Err(LcuError::StatusDetail {
                status,
                detail: detail.chars().take(180).collect(),
            });
        }
        let created: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))?;
        let new_id = created.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        if new_id > 0 {
            let _ = self
                .http
                .put(self.url("/lol-perks/v1/currentpage")?)
                .header("Authorization", self.info.auth_header())
                .json(&new_id)
                .send()
                .await;
        }
        Ok(RuneImportOutcome {
            action: if existing_id.is_some() {
                "updated".to_string()
            } else {
                "created".to_string()
            },
            page_name: DEDICATED_RUNE_PAGE_NAME.to_string(),
            page_id: new_id,
        })
    }

    pub async fn set_summoner_spells(&self, spell1_id: i64, spell2_id: i64) -> Result<(), LcuError> {
        let body = serde_json::json!({
            "spell1Id": spell1_id,
            "spell2Id": spell2_id
        });
        let resp = self
            .http
            .patch(self.url("/lol-champ-select/v1/session/my-selection")?)
            .header("Authorization", self.info.auth_header())
            .json(&body)
            .send()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(LcuError::Status(resp.status().as_u16()));
        }
        Ok(())
    }

    /// Replaces only the dedicated `LOL_LOLCOACH_ACTIVE` item set in the League client shop,
    /// leaving all user-created custom item sets completely untouched.
    pub async fn import_item_set(&self, payload: &ItemSetPayload) -> Result<String, LcuError> {
        let summoner = self.get_current_summoner().await?;
        if summoner.summoner_id <= 0 {
            return Err(LcuError::NotRunning);
        }
        let path = format!("/lol-item-sets/v1/item-sets/{}/sets", summoner.summoner_id);
        let existing = self.get_json(&path).await?;
        let mut container = if existing.is_object() {
            existing
        } else {
            serde_json::json!({
                "accountId": summoner.account_id,
                "itemSets": []
            })
        };

        let make_block = |title: &str, ids: &[i64]| -> Option<serde_json::Value> {
            let mut counts: Vec<(i64, i64)> = Vec::new();
            for &id in ids {
                if id <= 0 {
                    continue;
                }
                if let Some(entry) = counts.iter_mut().find(|(eid, _)| *eid == id) {
                    entry.1 += 1;
                } else {
                    counts.push((id, 1));
                }
            }
            if counts.is_empty() {
                return None;
            }
            Some(serde_json::json!({
                "type": title,
                "items": counts
                    .into_iter()
                    .map(|(id, count)| serde_json::json!({ "id": id.to_string(), "count": count }))
                    .collect::<Vec<_>>()
            }))
        };

        let mut blocks = Vec::new();
        if let Some(b) = make_block("Starting Items", &payload.starting_items) {
            blocks.push(b);
        }
        if let Some(b) = make_block("Item Build", &payload.core_items) {
            blocks.push(b);
        }
        let alt_source = if !payload.alternate_items.is_empty() {
            &payload.alternate_items
        } else {
            &payload.situational_items
        };
        if let Some(b) = make_block("Alternate Items", alt_source) {
            blocks.push(b);
        }
        if let Some(b) = make_block("Potions & Optionals", &payload.potions_optionals) {
            blocks.push(b);
        }

        let new_set = serde_json::json!({
            "uid": DEDICATED_ITEM_SET_UID,
            "title": payload.title,
            "type": "custom",
            "map": "SR",
            "mode": "CLASSIC",
            "sortrank": 0,
            "priority": true,
            "isGlobalForMaps": false,
            "isGlobalForChampions": false,
            "associatedMaps": [11],
            "associatedChampions": [payload.champ_id],
            "blocks": blocks
        });

        let mut sets: Vec<serde_json::Value> = container
            .get("itemSets")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.get("uid").and_then(|v| v.as_str()) != Some(DEDICATED_ITEM_SET_UID))
            .collect();
        sets.insert(0, new_set.clone());

        let now_ms = chrono::Utc::now().timestamp_millis();
        container["timestamp"] = serde_json::json!(now_ms);
        container["itemSets"] = serde_json::Value::Array(sets);

        let resp = self
            .http
            .put(self.url(&path)?)
            .header("Authorization", self.info.auth_header())
            .json(&container)
            .send()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))?;
        if resp.status().is_success() {
            return Ok(payload.title.clone());
        }

        // Fallback: some client builds accept POST with the single set payload.
        let put_status = resp.status().as_u16();
        let put_detail = resp.text().await.unwrap_or_default();
        let post_resp = self
            .http
            .post(self.url(&path)?)
            .header("Authorization", self.info.auth_header())
            .json(&new_set)
            .send()
            .await
            .map_err(|e| LcuError::Http(e.to_string()))?;
        if post_resp.status().is_success() {
            return Ok(payload.title.clone());
        }
        Err(LcuError::StatusDetail {
            status: put_status,
            detail: put_detail.chars().take(180).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn parse_lockfile_valid_and_invalid() {
        let ok = parse_lockfile("LeagueClient:1234:54321:secretpw:https").expect("valid");
        assert_eq!(ok.port, 54321);
        assert_eq!(ok.pid, 1234);
        assert_eq!(ok.base_url(), "https://127.0.0.1:54321");
        assert!(ok.auth_header().starts_with("Basic "));
        assert!(parse_lockfile("corrupted:data").is_err());
        assert!(parse_lockfile("LeagueClient:1:0:pw:https").is_err());
    }

    #[test]
    fn sanitize_champ_select_hides_random_allies_and_keeps_roster_premade() {
        let raw = serde_json::json!({
            "localPlayerCellId": 0,
            "bans": { "myTeamBans": [777], "theirTeamBans": [112] },
            "myTeam": [
                { "cellId": 0, "championId": 103, "assignedPosition": "middle", "puuid": "me" },
                { "cellId": 1, "championId": 254, "assignedPosition": "jungle", "puuid": "friend-p" },
                { "cellId": 2, "championId": 266, "assignedPosition": "top", "puuid": "random-p" }
            ],
            "theirTeam": [
                { "cellId": 5, "championId": 61, "assignedPosition": "middle", "puuid": "enemy-p" }
            ]
        });
        let mut premades = HashMap::new();
        premades.insert("friend-p".to_string(), "Amigo#LAN".to_string());
        premades.insert("random-p".to_string(), "ShouldNotLeak#LAN".to_string());

        let mut roster = HashSet::new();
        roster.insert("amigo#lan".to_string());

        let sanitized = sanitize_champ_select(&raw, &premades, &roster);
        assert_eq!(sanitized.assigned_position, "MIDDLE");
        assert_eq!(sanitized.my_team[0].label, "Tú");
        assert_eq!(sanitized.my_team[1].premade_riot_id.as_deref(), Some("Amigo#LAN"));
        assert_eq!(sanitized.my_team[2].label, "Aliado 3");
        assert_eq!(sanitized.my_team[2].premade_riot_id, None);
        assert_eq!(sanitized.their_team[0].label, "Rival 1");
    }

    #[test]
    fn order_summoner_spells_respects_flash_key_d_or_f() {
        assert_eq!(order_summoner_spells(4, 14, "D"), (4, 14));
        assert_eq!(order_summoner_spells(14, 4, "D"), (4, 14));
        assert_eq!(order_summoner_spells(4, 14, "F"), (14, 4));
        assert_eq!(order_summoner_spells(11, 4, "F"), (11, 4));
        assert_eq!(order_summoner_spells(14, 12, "F"), (14, 12));
    }

    #[test]
    fn plan_rune_page_upsert_targets_only_lolcoach() {
        let pages = vec![
            serde_json::json!({"id": 1, "name": "MiPaginaMain", "isEditable": true}),
            serde_json::json!({"id": 2, "name": "LoLCoach", "isEditable": false}),
        ];
        assert_eq!(plan_rune_page_upsert(&pages), RuneUpsertPlan::CreateNew);

        let pages_with_editable = vec![
            serde_json::json!({"id": 1, "name": "MiPaginaMain", "isEditable": true}),
            serde_json::json!({"id": 9, "name": "LoLCoach", "isEditable": true}),
        ];
        assert_eq!(
            plan_rune_page_upsert(&pages_with_editable),
            RuneUpsertPlan::UpdateExisting { page_id: 9 }
        );
    }
}
