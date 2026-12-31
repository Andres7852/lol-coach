export interface AppSettings {
  region: string;
  saved_riot_id: string | null;
  saved_puuid: string | null;
  snapshot_manifest_url: string;
  gemini_model: string;
  onboarding_done: boolean;
  flash_key: "D" | "F";
}

export interface SnapshotMeta {
  snapshot_version: string;
  patch: string;
  built_at: string;
}

export interface ChampionCatalogEntry {
  champ_id: number;
  key_name: string;
  name: string;
  title: string;
  damage_hint: string;
  icon_url: string;
  splash_url: string;
  loading_url: string;
}

export interface LcuSummoner {
  puuid: string;
  game_name: string;
  tag_line: string;
  profile_icon_id: number;
  summoner_level: number;
}

export interface SavedAccountRef {
  puuid: string;
  riot_id: string;
  region: string;
}

export type ActiveAccountState =
  | {
      state: "VerifiedLcu";
      puuid: string;
      riot_id: string;
      profile_icon_id: number;
      summoner_level: number;
    }
  | {
      state: "LinkedRiotId";
      puuid: string;
      riot_id: string;
      region: string;
    }
  | {
      state: "Mismatch";
      lcu: LcuSummoner;
      saved: SavedAccountRef;
    }
  | { state: "Unlinked" };

export interface SummonerProfile {
  puuid: string;
  riot_id: string;
  region: string;
  profile_icon_id: number;
  summoner_level: number;
  solo_rank: string | null;
  solo_lp: number | null;
  flex_rank: string | null;
  flex_lp: number | null;
  verified_source: string;
  last_synced: string;
}

export interface MasteryRecord {
  puuid: string;
  champ_id: number;
  mastery_level: number;
  mastery_points: number;
  last_play_time: number;
}

export interface StoredMatchSummary {
  match_id: string;
  queue_id: number;
  patch: string;
  game_creation: number;
  duration_sec: number;
  summary_json: string;
  has_timeline: boolean;
}

export interface ParsedMatchInfo {
  championId: number;
  championName: string;
  teamPosition: string;
  win: boolean;
  kills: number;
  deaths: number;
  assists: number;
  cs: number;
  visionScore: number;
}

export interface FriendEntry {
  riot_id: string;
  puuid: string | null;
  region: string;
  preferred_roles: string[];
  cached_pool_json: string;
  last_synced: string | null;
}

export interface ChampSelectSlot {
  cell_id: number;
  champion_id: number;
  assigned_position: string;
  label: string;
  is_local_player: boolean;
  premade_riot_id: string | null;
}

export interface SanitizedChampSelect {
  local_cell_id: number;
  assigned_position: string;
  ally_bans: number[];
  enemy_bans: number[];
  my_team: ChampSelectSlot[];
  their_team: ChampSelectSlot[];
}

export interface SyncSummary {
  fetched_matches: number;
  skipped_cached: number;
  fetched_timelines: number;
  masteries_updated: number;
}

export interface SyncProgressEvent {
  current: number;
  total: number;
  match_id: string;
}

export interface BootstrapPayload {
  settings: AppSettings;
  has_riot_key: boolean;
  has_gemini_key: boolean;
  snapshot_meta: SnapshotMeta | null;
  account_state: ActiveAccountState;
  profile: SummonerProfile | null;
  top_masteries: MasteryRecord[];
  recent_matches: StoredMatchSummary[];
  friends: FriendEntry[];
  gameflow_phase: string;
}
