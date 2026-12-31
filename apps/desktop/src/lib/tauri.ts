import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActiveAccountState,
  AppSettings,
  BootstrapPayload,
  ChampionCatalogEntry,
  FriendEntry,
  SanitizedChampSelect,
  StoredMatchSummary,
  SyncProgressEvent,
  SyncSummary,
} from "./types";

export const getBootstrap = () => invoke<BootstrapPayload>("get_bootstrap");

export const saveApiKeys = (riotKey?: string, geminiKey?: string) =>
  invoke<void>("save_api_keys", {
    riotKey: riotKey ?? null,
    geminiKey: geminiKey ?? null,
  });

export const updateSettings = (settings: AppSettings) =>
  invoke<void>("update_settings", { settings });

export const linkAccountByRiotId = (region: string, riotId: string) =>
  invoke<ActiveAccountState>("link_account_by_riot_id", { region, riotId });

export const acceptLcuAccount = (region: string) =>
  invoke<ActiveAccountState>("accept_lcu_account", { region });

export const syncActiveHistory = (start = 0, count = 30) =>
  invoke<SyncSummary>("sync_active_history", { start, count });

export const triggerSnapshotSync = () =>
  invoke<{ status: string; meta?: { patch: string; snapshot_version: string }; reason?: string }>(
    "trigger_snapshot_sync"
  );

export const getLiveChampSelect = () =>
  invoke<SanitizedChampSelect | null>("get_live_champ_select");

export const saveFriend = (entry: FriendEntry) =>
  invoke<FriendEntry[]>("save_friend", { entry });

export const removeFriend = (riotId: string) =>
  invoke<FriendEntry[]>("remove_friend", { riotId });

export const syncFriendChampionPool = (
  riotId: string,
  region: string,
  preferredRoles: string[]
) =>
  invoke<FriendEntry>("sync_friend_champion_pool", {
    riotId,
    region,
    preferredRoles,
  });

export const listMatchesPage = (limit: number, offset: number) =>
  invoke<StoredMatchSummary[]>("list_matches_page", { limit, offset });

export const onSyncProgress = (
  handler: (payload: SyncProgressEvent) => void
): Promise<UnlistenFn> =>
  listen<SyncProgressEvent>("sync-progress", (ev) => handler(ev.payload));

export interface DraftCandidate {
  champ_id: number;
  name: string;
  role: string;
  damage_hint: string;
  total_score: number;
  counter_score: number;
  synergy_score: number;
  meta_score: number;
  personal_score: number;
  comp_balance_score: number;
  confidence: string;
  sources: string[];
  games_sample: number;
}

export interface RunePageOption {
  primary_style: number;
  secondary_style: number;
  primary_perks: number[];
  secondary_perks: number[];
  stat_perks: number[];
  games: number;
  wins?: number | null;
}

export interface AlternateItemHint {
  item_id: number;
  reason: string;
}

export interface BuildOption {
  option_index: number;
  label: string;
  archetype: string;
  source_scope: string;
  games: number;
  winrate: number;
  wpa_delta: number;
  rune_note: string | null;
  runes: RunePageOption | null;
  spells: number[];
  starting_items: number[];
  core_items: number[];
  alternate_items: AlternateItemHint[];
  potions_optionals: number[];
  situational_items: number[];
  skill_order: string | null;
}

export interface DynamicBuildRecommendation {
  champ_id: number;
  role: string;
  enemy_champ_id: number;
  source_scope: string;
  games: number;
  winrate: number;
  rune_pages_json: string;
  spells_json: string;
  core_items_json: string;
  situational_items_json: string;
  situational_notes: string[];
  options: BuildOption[];
}

export interface AssetEntry {
  id: number;
  name: string;
  icon_url: string;
}

export interface LoadoutAssets {
  patch: string;
  items: Record<number, AssetEntry>;
  runes: Record<number, AssetEntry>;
  spells: Record<number, AssetEntry>;
}

export interface TeamDamageProfile {
  ap: number;
  ad: number;
  hybrid: number;
  frontline: number;
}

export interface BanSuggestion {
  champ_id: number;
  games: number;
  winrate_against: number | null;
  reason: string;
}

export interface DraftInsights {
  ally_profile: TeamDamageProfile;
  enemy_profile: TeamDamageProfile;
  estimated_win_prob: number;
  alerts: string[];
  suggested_bans: number[];
  champ_bans: BanSuggestion[];
}

export interface FullLoadoutOutcome {
  runes: string | null;
  spells: string | null;
  item_set: string | null;
  warnings: string[];
}

export interface PostGameReport {
  match_id: string;
  champ_id: number;
  role: string;
  win: boolean;
  has_timeline: boolean;
  cs10: number | null;
  cs_per_min: number;
  gd10: number | null;
  gd14: number | null;
  deaths_pre10: number;
  gank_deaths_pre10: number;
  high_cost_deaths: number;
  obj_participations: number;
  kp: number;
  vision_per_min: number;
  dmg_share: number;
  control_wards: number;
  comparisons: Array<{
    metric: string;
    player_value: number;
    p25: number;
    p50: number;
    p75: number;
    delta_vs_p50: number;
    benchmark_scope: string;
  }>;
  strengths: string[];
  leaks: string[];
  events: Array<{ phase: string; minute: string; description: string }>;
}

export const getDraftRecommendations = (
  targetRole: string,
  allyPicks: Array<[number, string]>,
  enemyPicks: Array<[number, string]>,
  bannedIds: number[]
) =>
  invoke<DraftCandidate[]>("get_draft_recommendations", {
    targetRole,
    allyPicks,
    enemyPicks,
    bannedIds,
  });

export const getDynamicBuild = (
  champId: number,
  role: string,
  laneEnemyId: number | null,
  enemyTeamIds: number[]
) =>
  invoke<DynamicBuildRecommendation | null>("get_dynamic_build", {
    champId,
    role,
    laneEnemyId,
    enemyTeamIds,
  });

export const askGeminiCoach = (
  mode: "draft" | "postgame",
  compactJson: unknown,
  matchId?: string
) =>
  invoke<string>("ask_gemini_coach", {
    mode,
    compactJson,
    matchId: matchId ?? null,
  });

export const analyzeCachedMatch = (
  matchId: string,
  benchmarkRegionGroup?: string,
  benchmarkEloTier?: string
) =>
  invoke<PostGameReport>("analyze_cached_match", {
    matchId,
    benchmarkRegionGroup: benchmarkRegionGroup ?? null,
    benchmarkEloTier: benchmarkEloTier ?? null,
  });

export interface TeamDraftPlan {
  total_score: number;
  assignments: Array<{
    riot_id: string;
    role: string;
    champ_id: number;
    champ_name: string;
    score: number;
  }>;
}

export const getPremadeTeamPlans = (
  friends: Array<{
    riot_id: string;
    role: string;
    mastery: Record<number, [number, number, number]>;
  }>,
  fixedAllies: Array<[number, string]>,
  enemies: Array<[number, string]>,
  bannedIds: number[]
) =>
  invoke<TeamDraftPlan[]>("get_premade_team_plans", {
    friends,
    fixedAllies,
    enemies,
    bannedIds,
  });

export const getChampionCatalog = () =>
  invoke<ChampionCatalogEntry[]>("get_champion_catalog");

export const getLoadoutAssets = () =>
  invoke<LoadoutAssets>("get_loadout_assets");

export const getDraftInsights = (
  allyIds: number[],
  enemyIds: number[],
  bannedIds: number[],
  targetRole: string,
  selectedChampId?: number | null
) =>
  invoke<DraftInsights>("get_draft_insights", {
    allyIds,
    enemyIds,
    bannedIds,
    targetRole,
    selectedChampId: selectedChampId ?? null,
  });

export const importFullLoadout = (payload: {
  runes?: {
    primary_style_id: number;
    sub_style_id: number;
    selected_perk_ids: number[];
  } | null;
  spells?: [number, number] | null;
  itemSet?: {
    champ_id: number;
    title: string;
    starting_items?: number[];
    core_items: number[];
    alternate_items?: number[];
    potions_optionals?: number[];
    situational_items: number[];
  } | null;
  flashKey?: "D" | "F" | null;
}) =>
  invoke<FullLoadoutOutcome>("import_full_loadout", {
    runes: payload.runes ?? null,
    spells: payload.spells ?? null,
    itemSet: payload.itemSet ?? null,
    flashKey: payload.flashKey ?? null,
  });

export const onLcuPhaseChanged = (
  handler: (phase: string) => void
): Promise<UnlistenFn> =>
  listen<string>("lcu-phase-changed", (ev) => handler(ev.payload));

export const onChampSelectUpdated = (
  handler: (session: SanitizedChampSelect | null) => void
): Promise<UnlistenFn> =>
  listen<SanitizedChampSelect | null>("lcu-champ-select-updated", (ev) =>
    handler(ev.payload)
  );

export const onGameEnded = (
  handler: (phase: string) => void
): Promise<UnlistenFn> =>
  listen<string>("lcu-game-ended", (ev) => handler(ev.payload));

export const importLolCoachRunes = (payload: {
  primary_style_id: number;
  sub_style_id: number;
  selected_perk_ids: number[];
}) =>
  invoke<{ action: string; page_name: string; page_id: number }>("import_lolcoach_runes", {
    payload,
  });

export interface TierListEntry {
  champ_id: number;
  name: string;
  role: string;
  damage_hint: string;
  tags: string[];
  games: number;
  wins: number;
  winrate: number;
  pickrate: number;
  banrate: number;
  score: number;
  tier: string;
  source: string;
}

export interface ChampionPairStat {
  champ_id: number;
  name: string;
  damage_hint: string;
  games: number;
  wins: number;
  winrate: number;
  avg_gd10: number | null;
}

export interface ChampionDetail {
  champ_id: number;
  name: string;
  role: string;
  best_matchups: ChampionPairStat[];
  worst_matchups: ChampionPairStat[];
  best_synergies: ChampionPairStat[];
}

export interface PoolChampionItem {
  champ_id: number;
  name: string;
  damage_hint: string;
  tags: string[];
  mastery_level: number;
  mastery_points: number;
  personal_games: number;
  personal_wins: number;
  personal_wr: number;
  meta_games: number;
  meta_wr: number;
  verdict: string;
  reason: string;
}

export interface ChampionPoolReport {
  role: string;
  playstyle: string;
  current_pool: PoolChampionItem[];
  coverage: {
    ad: number;
    ap: number;
    hybrid: number;
    frontline: number;
    total: number;
  };
  gaps: string[];
  suggestions: Array<{
    champ_id: number;
    name: string;
    damage_hint: string;
    tags: string[];
    meta_wr: number;
    meta_games: number;
    fit_score: number;
    reason: string;
  }>;
}

export interface ProfileAggregateStats {
  total_games: number;
  wins: number;
  losses: number;
  winrate: number;
  avg_kda: number;
  avg_cs_per_min: number;
  avg_vision_per_min: number;
  current_streak: number;
  by_role: Array<{
    role: string;
    games: number;
    wins: number;
    winrate: number;
  }>;
  by_champion: Array<{
    champ_id: number;
    champ_name: string;
    role: string;
    games: number;
    wins: number;
    winrate: number;
    avg_kills: number;
    avg_deaths: number;
    avg_assists: number;
    avg_cs_per_min: number;
    avg_vision_per_min: number;
  }>;
}

export interface StorageStats {
  user_db_bytes: number;
  snapshot_db_bytes: number;
  cached_matches: number;
  mastery_count: number;
}

export const getTierList = (role: string, source: string, limit = 100) =>
  invoke<TierListEntry[]>("get_tier_list", { role, source, limit });

export const getChampionDetail = (champId: number, role: string, regionGroup?: string) =>
  invoke<ChampionDetail>("get_champion_detail", {
    champId,
    role,
    regionGroup: regionGroup ?? null,
  });

export const getChampionPoolReport = (role: string, playstyle: string) =>
  invoke<ChampionPoolReport>("get_champion_pool_report", { role, playstyle });

export const getProfileStats = () => invoke<ProfileAggregateStats>("get_profile_stats");

export const getStorageStats = () => invoke<StorageStats>("get_storage_stats");

export const compactLocalDb = () => invoke<StorageStats>("compact_local_db");
