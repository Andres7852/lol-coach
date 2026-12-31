use crate::draft_engine::smooth_winrate;
use crate::user_db::{list_recent_matches, list_top_masteries};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierListEntry {
    pub champ_id: i64,
    pub name: String,
    pub role: String,
    pub damage_hint: String,
    pub tags: Vec<String>,
    pub games: i64,
    pub wins: i64,
    pub winrate: f64,
    pub pickrate: f64,
    pub banrate: f64,
    pub score: f64,
    pub tier: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionPairStat {
    pub champ_id: i64,
    pub name: String,
    pub damage_hint: String,
    pub games: i64,
    pub wins: i64,
    pub winrate: f64,
    pub avg_gd10: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionDetail {
    pub champ_id: i64,
    pub name: String,
    pub role: String,
    pub best_matchups: Vec<ChampionPairStat>,
    pub worst_matchups: Vec<ChampionPairStat>,
    pub best_synergies: Vec<ChampionPairStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolChampionItem {
    pub champ_id: i64,
    pub name: String,
    pub damage_hint: String,
    pub tags: Vec<String>,
    pub mastery_level: i64,
    pub mastery_points: i64,
    pub personal_games: i64,
    pub personal_wins: i64,
    pub personal_wr: f64,
    pub meta_games: i64,
    pub meta_wr: f64,
    pub verdict: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolCoverage {
    pub ad: usize,
    pub ap: usize,
    pub hybrid: usize,
    pub frontline: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolSuggestion {
    pub champ_id: i64,
    pub name: String,
    pub damage_hint: String,
    pub tags: Vec<String>,
    pub meta_wr: f64,
    pub meta_games: i64,
    pub fit_score: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionPoolReport {
    pub role: String,
    pub playstyle: String,
    pub current_pool: Vec<PoolChampionItem>,
    pub coverage: PoolCoverage,
    pub gaps: Vec<String>,
    pub suggestions: Vec<PoolSuggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RolePerfSummary {
    pub role: String,
    pub games: i64,
    pub wins: i64,
    pub winrate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonalChampPerf {
    pub champ_id: i64,
    pub champ_name: String,
    pub role: String,
    pub games: i64,
    pub wins: i64,
    pub winrate: f64,
    pub avg_kills: f64,
    pub avg_deaths: f64,
    pub avg_assists: f64,
    pub avg_cs_per_min: f64,
    pub avg_vision_per_min: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileAggregateStats {
    pub total_games: i64,
    pub wins: i64,
    pub losses: i64,
    pub winrate: f64,
    pub avg_kda: f64,
    pub avg_cs_per_min: f64,
    pub avg_vision_per_min: f64,
    pub current_streak: i64, // positive = win streak, negative = loss streak
    pub by_role: Vec<RolePerfSummary>,
    pub by_champion: Vec<PersonalChampPerf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageStats {
    pub user_db_bytes: u64,
    pub snapshot_db_bytes: u64,
    pub cached_matches: i64,
    pub mastery_count: i64,
}

#[derive(Debug, Clone)]
struct ChampMeta {
    name: String,
    damage_hint: String,
    tags: Vec<String>,
    defense_stat: i64,
}

fn load_champ_map(snap: &Connection) -> HashMap<i64, ChampMeta> {
    let mut map = HashMap::new();
    let Ok(mut stmt) = snap.prepare(
        "SELECT champ_id, name, damage_hint, tags_json, defense_stat FROM champions",
    ) else {
        return map;
    };
    if let Ok(rows) = stmt.query_map([], |r| {
        let tags_raw: String = r.get(3)?;
        let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
        Ok((
            r.get::<_, i64>(0)?,
            ChampMeta {
                name: r.get(1)?,
                damage_hint: r.get(2)?,
                tags,
                defense_stat: r.get(4)?,
            },
        ))
    }) {
        for (id, meta) in rows.flatten() {
            map.insert(id, meta);
        }
    }
    map
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn tier_from_percentile(rank_idx: usize, total: usize) -> &'static str {
    if total == 0 {
        return "B";
    }
    let pct = rank_idx as f64 / total as f64;
    if pct < 0.08 {
        "S+"
    } else if pct < 0.22 {
        "S"
    } else if pct < 0.48 {
        "A"
    } else if pct < 0.78 {
        "B"
    } else {
        "C"
    }
}

fn is_frontline(meta: &ChampMeta) -> bool {
    meta.defense_stat >= 7 || meta.tags.iter().any(|t| t == "Tank" || t == "Fighter")
}

/// Computes personal `(games, wins)` per champion from locally cached matches.
pub fn compute_personal_wr_map(user_conn: &Connection) -> HashMap<i64, (i64, i64)> {
    let Ok(matches) = list_recent_matches(user_conn, 500, 0) else {
        return HashMap::new();
    };
    let mut out: HashMap<i64, (i64, i64)> = HashMap::new();
    for m in matches {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&m.summary_json) else {
            continue;
        };
        let cid = v.get("championId").and_then(|x| x.as_i64()).unwrap_or(0);
        if cid <= 0 {
            continue;
        }
        let win = v.get("win").and_then(|x| x.as_bool()).unwrap_or(false);
        let entry = out.entry(cid).or_insert((0, 0));
        entry.0 += 1;
        if win {
            entry.1 += 1;
        }
    }
    out
}

/// Aggregates cached personal matches into an iTero-style profile performance summary.
pub fn compute_profile_stats(user_conn: &Connection) -> ProfileAggregateStats {
    let matches = list_recent_matches(user_conn, 500, 0).unwrap_or_default();
    let mut total_games: i64 = 0;
    let mut wins: i64 = 0;
    let mut sum_kills: f64 = 0.0;
    let mut sum_deaths: f64 = 0.0;
    let mut sum_assists: f64 = 0.0;
    let mut sum_cs_min: f64 = 0.0;
    let mut sum_vis_min: f64 = 0.0;
    let mut current_streak: i64 = 0;
    let mut streak_sign: i64 = 0;
    let mut streak_open = true;

    let mut by_role_map: HashMap<String, (i64, i64)> = HashMap::new();
    let mut by_champ_map: HashMap<i64, (String, HashMap<String, i64>, i64, i64, f64, f64, f64, f64, f64)> =
        HashMap::new();

    for m in &matches {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&m.summary_json) else {
            continue;
        };
        let win = v.get("win").and_then(|x| x.as_bool()).unwrap_or(false);
        let cid = v.get("championId").and_then(|x| x.as_i64()).unwrap_or(0);
        let cname = v
            .get("championName")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let role = v
            .get("teamPosition")
            .and_then(|x| x.as_str())
            .unwrap_or("MIDDLE")
            .to_ascii_uppercase();
        let kills = v.get("kills").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let deaths = v.get("deaths").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let assists = v.get("assists").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let cs = v.get("cs").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let vision = v.get("visionScore").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let minutes = (m.duration_sec as f64 / 60.0).max(1.0);
        let cs_min = cs / minutes;
        let vis_min = vision / minutes;

        total_games += 1;
        if win {
            wins += 1;
        }
        sum_kills += kills;
        sum_deaths += deaths;
        sum_assists += assists;
        sum_cs_min += cs_min;
        sum_vis_min += vis_min;

        if streak_open {
            let sign = if win { 1 } else { -1 };
            if streak_sign == 0 {
                streak_sign = sign;
                current_streak = sign;
            } else if streak_sign == sign {
                current_streak += sign;
            } else {
                streak_open = false;
            }
        }

        if !role.is_empty() {
            let re = by_role_map.entry(role.clone()).or_insert((0, 0));
            re.0 += 1;
            if win {
                re.1 += 1;
            }
        }

        if cid > 0 {
            let ce = by_champ_map
                .entry(cid)
                .or_insert_with(|| (cname, HashMap::new(), 0, 0, 0.0, 0.0, 0.0, 0.0, 0.0));
            *ce.1.entry(role).or_insert(0) += 1;
            ce.2 += 1;
            if win {
                ce.3 += 1;
            }
            ce.4 += kills;
            ce.5 += deaths;
            ce.6 += assists;
            ce.7 += cs_min;
            ce.8 += vis_min;
        }
    }

    let mut by_role: Vec<RolePerfSummary> = by_role_map
        .into_iter()
        .map(|(role, (g, w))| RolePerfSummary {
            role,
            games: g,
            wins: w,
            winrate: if g > 0 { round1((w as f64 / g as f64) * 100.0) } else { 0.0 },
        })
        .collect();
    by_role.sort_by(|a, b| b.games.cmp(&a.games).then_with(|| b.winrate.total_cmp(&a.winrate)));

    let mut by_champion: Vec<PersonalChampPerf> = by_champ_map
        .into_iter()
        .map(|(cid, (name, roles, g, w, k, d, a, cs_m, vis_m))| {
            let top_role = roles
                .into_iter()
                .max_by_key(|(_, cnt)| *cnt)
                .map(|(r, _)| r)
                .unwrap_or_else(|| "MIDDLE".to_string());
            let gf = g.max(1) as f64;
            PersonalChampPerf {
                champ_id: cid,
                champ_name: name,
                role: top_role,
                games: g,
                wins: w,
                winrate: round1((w as f64 / gf) * 100.0),
                avg_kills: round1(k / gf),
                avg_deaths: round1(d / gf),
                avg_assists: round1(a / gf),
                avg_cs_per_min: round1(cs_m / gf),
                avg_vision_per_min: round2(vis_m / gf),
            }
        })
        .collect();
    by_champion.sort_by(|a, b| b.games.cmp(&a.games).then_with(|| b.winrate.total_cmp(&a.winrate)));

    let gf = total_games.max(1) as f64;
    let avg_kda = if total_games > 0 {
        round2((sum_kills + sum_assists) / sum_deaths.max(1.0))
    } else {
        0.0
    };

    ProfileAggregateStats {
        total_games,
        wins,
        losses: total_games - wins,
        winrate: if total_games > 0 { round1((wins as f64 / gf) * 100.0) } else { 0.0 },
        avg_kda,
        avg_cs_per_min: if total_games > 0 { round1(sum_cs_min / gf) } else { 0.0 },
        avg_vision_per_min: if total_games > 0 { round2(sum_vis_min / gf) } else { 0.0 },
        current_streak,
        by_role,
        by_champion,
    }
}

/// Queries the Meta Tier List for a role and source (`GLOBAL_HIGH`, `LA1`, or `PRO`).
pub fn query_tier_list(
    snap: &Connection,
    patch: &str,
    role: &str,
    source_filter: &str,
    limit: usize,
) -> Vec<TierListEntry> {
    let champs = load_champ_map(snap);
    let upper_src = source_filter.to_ascii_uppercase();
    let role_upper = role.to_ascii_uppercase();
    let is_all_roles = role_upper == "ALL" || role_upper.is_empty();

    let mut bans_by_champ: HashMap<i64, i64> = HashMap::new();
    let mut agg: HashMap<(i64, String), (i64, i64, i64)> = HashMap::new();

    if upper_src == "PRO" {
        if let Ok(mut stmt) = snap.prepare(
            "SELECT champ_id, role, games, wins, picks, bans FROM champion_role_stats WHERE source = 'pro'",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            }) {
                for (cid, r_str, g, w, picks, bans) in rows.flatten() {
                    if bans > 0 {
                        *bans_by_champ.entry(cid).or_insert(0) += bans;
                    }
                    if r_str == "ALL" || (!is_all_roles && r_str != role_upper) {
                        continue;
                    }
                    let e = agg.entry((cid, r_str)).or_insert((0, 0, 0));
                    e.0 += g;
                    e.1 += w;
                    e.2 += picks;
                }
            }
        }
    } else {
        let region = if upper_src == "LA1" { "LA1" } else { "GLOBAL_HIGH" };
        if let Ok(mut stmt) = snap.prepare(
            "SELECT champ_id, role, games, wins, picks, bans
             FROM champion_role_stats
             WHERE patch = ?1 AND region_group = ?2 AND source = 'soloq'",
        ) {
            if let Ok(rows) = stmt.query_map(params![patch, region], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            }) {
                for (cid, r_str, g, w, picks, bans) in rows.flatten() {
                    if bans > 0 {
                        *bans_by_champ.entry(cid).or_insert(0) += bans;
                    }
                    if r_str == "ALL" || (!is_all_roles && r_str != role_upper) {
                        continue;
                    }
                    let e = agg.entry((cid, r_str)).or_insert((0, 0, 0));
                    e.0 += g;
                    e.1 += w;
                    e.2 += picks;
                }
            }
        }
    }

    let total_picks: i64 = agg.values().map(|v| v.2).sum::<i64>().max(1);
    let est_matches = if is_all_roles {
        (total_picks as f64 / 10.0).max(1.0)
    } else {
        (total_picks as f64 / 2.0).max(1.0)
    };

    let mut entries: Vec<TierListEntry> = agg
        .into_iter()
        .filter(|(_, (g, _, _))| *g > 0)
        .map(|((cid, r_str), (games, wins, picks))| {
            let meta = champs.get(&cid);
            let wr_smoothed = smooth_winrate(wins as f64, games as f64, 0.50, 15.0);
            let raw_wr = (wins as f64 / games as f64) * 100.0;
            let pr = ((picks as f64 / est_matches) * 100.0).clamp(0.0, 100.0);
            let br = ((*bans_by_champ.get(&cid).unwrap_or(&0) as f64 / est_matches) * 100.0)
                .clamp(0.0, 100.0);
            let score = ((wr_smoothed - 0.50) * 420.0 + 50.0 + pr.min(25.0) * 0.6 + br.min(35.0) * 0.35)
                .clamp(0.0, 100.0);
            TierListEntry {
                champ_id: cid,
                name: meta.map(|m| m.name.clone()).unwrap_or_else(|| format!("Champ {cid}")),
                role: r_str,
                damage_hint: meta.map(|m| m.damage_hint.clone()).unwrap_or_else(|| "AD".to_string()),
                tags: meta.map(|m| m.tags.clone()).unwrap_or_default(),
                games,
                wins,
                winrate: round1(raw_wr),
                pickrate: round1(pr),
                banrate: round1(br),
                score: round1(score),
                tier: "B".to_string(),
                source: if upper_src == "PRO" {
                    "PRO".to_string()
                } else if upper_src == "LA1" {
                    "LA1".to_string()
                } else {
                    "KR/EUW M+".to_string()
                },
            }
        })
        .collect();

    entries.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| b.games.cmp(&a.games)));
    let total_entries = entries.len();
    for (idx, item) in entries.iter_mut().enumerate() {
        item.tier = tier_from_percentile(idx, total_entries).to_string();
    }
    entries.truncate(limit.clamp(1, 250));
    entries
}

/// Returns top favorable matchups, worst counters, and strongest ally synergies for a champion.
pub fn query_champion_detail(
    snap: &Connection,
    patch: &str,
    champ_id: i64,
    role: &str,
    region_group: &str,
    limit: usize,
) -> ChampionDetail {
    let champs = load_champ_map(snap);
    let role_upper = role.to_ascii_uppercase();
    let rgroup = if region_group.eq_ignore_ascii_case("LA1") {
        "LA1"
    } else {
        "GLOBAL_HIGH"
    };

    let mut matchup_map: HashMap<i64, (i64, i64, f64, i64)> = HashMap::new();
    if let Ok(mut stmt) = snap.prepare(
        "SELECT enemy_champ_id, games, wins, avg_gd10
         FROM matchup_stats
         WHERE champ_id = ?1 AND role = ?2
           AND ((patch = ?3 AND region_group = ?4) OR source = 'pro')",
    ) {
        if let Ok(rows) = stmt.query_map(params![champ_id, role_upper, patch, rgroup], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, Option<f64>>(3)?,
            ))
        }) {
            for (eid, g, w, gd10) in rows.flatten() {
                if eid <= 0 || g <= 0 {
                    continue;
                }
                let entry = matchup_map.entry(eid).or_insert((0, 0, 0.0, 0));
                entry.0 += g;
                entry.1 += w;
                if let Some(gd) = gd10 {
                    entry.2 += gd * g as f64;
                    entry.3 += g;
                }
            }
        }
    }

    let mut matchups: Vec<ChampionPairStat> = matchup_map
        .into_iter()
        .map(|(eid, (g, w, gd_sum, gd_n))| {
            let meta = champs.get(&eid);
            ChampionPairStat {
                champ_id: eid,
                name: meta.map(|m| m.name.clone()).unwrap_or_else(|| format!("Champ {eid}")),
                damage_hint: meta.map(|m| m.damage_hint.clone()).unwrap_or_else(|| "AD".to_string()),
                games: g,
                wins: w,
                winrate: round1((w as f64 / g as f64) * 100.0),
                avg_gd10: if gd_n > 0 { Some(round1(gd_sum / gd_n as f64)) } else { None },
            }
        })
        .collect();

    let mut best_matchups = matchups.clone();
    best_matchups.sort_by(|a, b| {
        let sa = smooth_winrate(a.wins as f64, a.games as f64, 0.50, 8.0);
        let sb = smooth_winrate(b.wins as f64, b.games as f64, 0.50, 8.0);
        sb.total_cmp(&sa).then_with(|| b.games.cmp(&a.games))
    });
    best_matchups.truncate(limit);

    matchups.sort_by(|a, b| {
        let sa = smooth_winrate(a.wins as f64, a.games as f64, 0.50, 8.0);
        let sb = smooth_winrate(b.wins as f64, b.games as f64, 0.50, 8.0);
        sa.total_cmp(&sb).then_with(|| b.games.cmp(&a.games))
    });
    matchups.truncate(limit);

    let mut syn_map: HashMap<i64, (i64, i64)> = HashMap::new();
    if let Ok(mut stmt) = snap.prepare(
        "SELECT champ_a, champ_b, games, wins
         FROM synergy_stats
         WHERE ((champ_a = ?1 AND role_a = ?2) OR (champ_b = ?1 AND role_b = ?2))
           AND ((patch = ?3 AND region_group = ?4) OR source = 'pro')",
    ) {
        if let Ok(rows) = stmt.query_map(params![champ_id, role_upper, patch, rgroup], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        }) {
            for (ca, cb, g, w) in rows.flatten() {
                let ally_id = if ca == champ_id { cb } else { ca };
                if ally_id <= 0 || g <= 0 {
                    continue;
                }
                let e = syn_map.entry(ally_id).or_insert((0, 0));
                e.0 += g;
                e.1 += w;
            }
        }
    }

    let mut best_synergies: Vec<ChampionPairStat> = syn_map
        .into_iter()
        .map(|(aid, (g, w))| {
            let meta = champs.get(&aid);
            ChampionPairStat {
                champ_id: aid,
                name: meta.map(|m| m.name.clone()).unwrap_or_else(|| format!("Champ {aid}")),
                damage_hint: meta.map(|m| m.damage_hint.clone()).unwrap_or_else(|| "AD".to_string()),
                games: g,
                wins: w,
                winrate: round1((w as f64 / g as f64) * 100.0),
                avg_gd10: None,
            }
        })
        .collect();
    best_synergies.sort_by(|a, b| {
        let sa = smooth_winrate(a.wins as f64, a.games as f64, 0.50, 8.0);
        let sb = smooth_winrate(b.wins as f64, b.games as f64, 0.50, 8.0);
        sb.total_cmp(&sa).then_with(|| b.games.cmp(&a.games))
    });
    best_synergies.truncate(limit);

    let cname = champs
        .get(&champ_id)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| format!("Champ {champ_id}"));

    ChampionDetail {
        champ_id,
        name: cname,
        role: role_upper,
        best_matchups,
        worst_matchups: matchups,
        best_synergies,
    }
}

fn matches_playstyle(style: &str, tags: &[String], defense_stat: i64) -> bool {
    match style {
        "agresivo" => tags.iter().any(|t| t == "Assassin" || t == "Fighter"),
        "escalado" => tags.iter().any(|t| t == "Marksman" || t == "Mage"),
        "engage" => defense_stat >= 6 || tags.iter().any(|t| t == "Tank"),
        "control" => tags.iter().any(|t| t == "Mage" || t == "Support"),
        _ => true,
    }
}

/// Builds an iTero-style Champion Pool Builder report with coverage gaps and targeted suggestions.
pub fn analyze_champion_pool(
    user_conn: &Connection,
    snap: &Connection,
    patch: &str,
    puuid: Option<&str>,
    role: &str,
    playstyle: &str,
) -> ChampionPoolReport {
    let role_upper = role.to_ascii_uppercase();
    let style_lower = playstyle.to_ascii_lowercase();
    let champs = load_champ_map(snap);
    let tier_entries = query_tier_list(snap, patch, &role_upper, "GLOBAL_HIGH", 200);
    let meta_by_id: HashMap<i64, &TierListEntry> =
        tier_entries.iter().map(|e| (e.champ_id, e)).collect();

    let personal_stats = compute_profile_stats(user_conn);
    let mut perf_by_id: HashMap<i64, &PersonalChampPerf> = HashMap::new();
    for cp in &personal_stats.by_champion {
        perf_by_id.insert(cp.champ_id, cp);
    }

    let masteries = match puuid {
        Some(p) => list_top_masteries(user_conn, p, 30).unwrap_or_default(),
        None => Vec::new(),
    };

    let mut candidate_ids: HashSet<i64> = HashSet::new();
    for cp in &personal_stats.by_champion {
        if cp.role == role_upper || role_upper == "ALL" {
            candidate_ids.insert(cp.champ_id);
        }
    }
    for m in masteries.iter().take(12) {
        if meta_by_id.contains_key(&m.champ_id) || role_upper == "ALL" {
            candidate_ids.insert(m.champ_id);
        }
    }

    let mastery_map: HashMap<i64, (i64, i64)> = masteries
        .iter()
        .map(|m| (m.champ_id, (m.mastery_level, m.mastery_points)))
        .collect();

    let mut current_pool: Vec<PoolChampionItem> = candidate_ids
        .into_iter()
        .map(|cid| {
            let meta = champs.get(&cid);
            let tier = meta_by_id.get(&cid);
            let perf = perf_by_id.get(&cid);
            let (mlvl, mpts) = mastery_map.get(&cid).copied().unwrap_or((0, 0));
            let pg = perf.map(|p| p.games).unwrap_or(0);
            let pw = perf.map(|p| p.wins).unwrap_or(0);
            let pwr = perf.map(|p| p.winrate).unwrap_or(0.0);
            let mg = tier.map(|t| t.games).unwrap_or(0);
            let mwr = tier.map(|t| t.winrate).unwrap_or(50.0);

            let (verdict, reason) = if pg >= 5 && pwr >= 52.0 {
                ("Mantener", "Rindes por encima del 52% en tu historial reciente.")
            } else if pg >= 5 && pwr < 46.0 {
                ("Revisar", "Winrate personal bajo en tus últimas partidas; evalúa rotarlo.")
            } else if mlvl >= 7 && mg > 0 {
                ("Mantener", "Alta maestría y presencia activa en el meta del rol.")
            } else {
                ("Practicar", "Buena base o pocas partidas recientes; define si entra a tu top 4.")
            };

            PoolChampionItem {
                champ_id: cid,
                name: meta.map(|m| m.name.clone()).unwrap_or_else(|| format!("Champ {cid}")),
                damage_hint: meta.map(|m| m.damage_hint.clone()).unwrap_or_else(|| "AD".to_string()),
                tags: meta.map(|m| m.tags.clone()).unwrap_or_default(),
                mastery_level: mlvl,
                mastery_points: mpts,
                personal_games: pg,
                personal_wins: pw,
                personal_wr: pwr,
                meta_games: mg,
                meta_wr: mwr,
                verdict: verdict.to_string(),
                reason: reason.to_string(),
            }
        })
        .collect();

    current_pool.sort_by(|a, b| {
        b.personal_games
            .cmp(&a.personal_games)
            .then_with(|| b.mastery_points.cmp(&a.mastery_points))
    });
    current_pool.truncate(10);

    let active_for_coverage = if current_pool.len() > 6 {
        &current_pool[..6]
    } else {
        &current_pool[..]
    };
    let active_total = active_for_coverage.len();

    let mut ad = 0usize;
    let mut ap = 0usize;
    let mut hybrid = 0usize;
    let mut frontline = 0usize;
    for item in active_for_coverage {
        match item.damage_hint.as_str() {
            "AD" => ad += 1,
            "AP" => ap += 1,
            _ => hybrid += 1,
        }
        if let Some(m) = champs.get(&item.champ_id) {
            if is_frontline(m) {
                frontline += 1;
            }
        }
    }

    let mut gaps = Vec::new();
    if active_for_coverage.is_empty() {
        gaps.push("Sin campeones detectados para este rol: construye una base de 3–4 picks.".into());
    } else {
        if ap == 0 && hybrid == 0 {
            gaps.push("Falta daño AP: añade 1 pick mágico para evitar composiciones full AD.".into());
        }
        if ad == 0 && hybrid == 0 {
            gaps.push("Falta daño AD: añade 1 pick físico para castigar composiciones anti-magia.".into());
        }
        if frontline == 0 && matches!(role_upper.as_str(), "TOP" | "JUNGLE" | "UTILITY") {
            gaps.push("Sin frontline/luchador: añade al menos 1 tanque o bruiser para equilibrar drafts.".into());
        }
        if current_pool.len() > 6 {
            gaps.push("Pool amplio (>6 champs): enfócate en 3–5 principales para subir más rápido.".into());
        }
    }

    let pool_ids: HashSet<i64> = current_pool.iter().map(|i| i.champ_id).collect();
    let need_ap = ap == 0 && hybrid == 0;
    let need_ad = ad == 0 && hybrid == 0;
    let need_frontline = frontline == 0 && matches!(role_upper.as_str(), "TOP" | "JUNGLE" | "UTILITY");

    let mut suggestions: Vec<PoolSuggestion> = tier_entries
        .iter()
        .filter(|e| !pool_ids.contains(&e.champ_id))
        .map(|e| {
            let meta = champs.get(&e.champ_id);
            let mut fit = e.score;
            let mut reasons = Vec::new();
            if need_ap && (e.damage_hint == "AP" || e.damage_hint == "HYBRID") {
                fit += 14.0;
                reasons.push("Cubre tu falta de AP");
            }
            if need_ad && (e.damage_hint == "AD" || e.damage_hint == "HYBRID") {
                fit += 14.0;
                reasons.push("Cubre tu falta de AD");
            }
            if need_frontline && meta.map(is_frontline).unwrap_or(false) {
                fit += 12.0;
                reasons.push("Aporta frontline");
            }
            if style_lower != "equilibrado"
                && matches_playstyle(&style_lower, &e.tags, meta.map(|m| m.defense_stat).unwrap_or(0))
            {
                fit += 10.0;
                reasons.push("Encaja con tu estilo");
            }
            if reasons.is_empty() {
                reasons.push("Fuerte en el meta KR/EUW Master+");
            }
            PoolSuggestion {
                champ_id: e.champ_id,
                name: e.name.clone(),
                damage_hint: e.damage_hint.clone(),
                tags: e.tags.clone(),
                meta_wr: e.winrate,
                meta_games: e.games,
                fit_score: round1(fit.clamp(0.0, 100.0)),
                reason: reasons.join(" · "),
            }
        })
        .collect();

    suggestions.sort_by(|a, b| {
        b.fit_score
            .total_cmp(&a.fit_score)
            .then_with(|| b.meta_games.cmp(&a.meta_games))
    });
    suggestions.truncate(5);

    ChampionPoolReport {
        role: role_upper,
        playstyle: style_lower,
        current_pool,
        coverage: PoolCoverage {
            ad,
            ap,
            hybrid,
            frontline,
            total: active_total,
        },
        gaps,
        suggestions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::user_db::open_user_db;

    fn seed_snapshot() -> Connection {
        let conn = Connection::open_in_memory().expect("open snap");
        conn.execute_batch(
            r#"
            CREATE TABLE champions (
                champ_id INTEGER PRIMARY KEY, key_name TEXT, name TEXT, title TEXT,
                tags_json TEXT, damage_hint TEXT, attack_stat INTEGER, magic_stat INTEGER,
                defense_stat INTEGER, icon_url TEXT
            );
            CREATE TABLE champion_role_stats (
                patch TEXT, region_group TEXT, role TEXT, elo_tier TEXT, champ_id INTEGER,
                source TEXT, games INTEGER, wins INTEGER, picks INTEGER, bans INTEGER
            );
            CREATE TABLE matchup_stats (
                patch TEXT, region_group TEXT, champ_id INTEGER, role TEXT, enemy_champ_id INTEGER,
                enemy_role TEXT, source TEXT, games INTEGER, wins INTEGER, avg_gd10 REAL, avg_csd10 REAL
            );
            CREATE TABLE synergy_stats (
                patch TEXT, region_group TEXT, champ_a INTEGER, role_a TEXT, champ_b INTEGER,
                role_b TEXT, source TEXT, games INTEGER, wins INTEGER
            );
            INSERT INTO champions VALUES (103,'Ahri','Ahri','','["Mage","Assassin"]','AP',3,8,4,'');
            INSERT INTO champions VALUES (238,'Zed','Zed','','["Assassin"]','AD',9,2,4,'');
            INSERT INTO champions VALUES (897,'KSante','KSante','','["Tank","Fighter"]','AD',7,2,9,'');
            INSERT INTO champions VALUES (254,'Vi','Vi','','["Fighter"]','AD',8,2,7,'');
            INSERT INTO champion_role_stats VALUES ('16.24','GLOBAL_HIGH','MIDDLE','MASTER+',103,'soloq',60,36,60,10);
            INSERT INTO champion_role_stats VALUES ('16.24','GLOBAL_HIGH','MIDDLE','MASTER+',238,'soloq',40,18,40,12);
            INSERT INTO champion_role_stats VALUES ('26.20','PRO','MIDDLE','PRO',103,'pro',12,8,12,5);
            INSERT INTO matchup_stats VALUES ('16.24','GLOBAL_HIGH',103,'MIDDLE',238,'MIDDLE','soloq',15,10,250.0,6.0);
            INSERT INTO synergy_stats VALUES ('16.24','GLOBAL_HIGH',103,'MIDDLE',254,'JUNGLE','soloq',12,9);
            "#,
        )
        .expect("seed");
        conn
    }

    #[test]
    fn tier_list_supports_soloq_and_cross_patch_pro_data() {
        let snap = seed_snapshot();
        let soloq = query_tier_list(&snap, "16.24", "MIDDLE", "GLOBAL_HIGH", 10);
        assert_eq!(soloq.len(), 2);
        assert_eq!(soloq[0].champ_id, 103);
        assert_eq!(soloq[0].tier, "S+");

        let pro = query_tier_list(&snap, "16.24", "MIDDLE", "PRO", 10);
        assert_eq!(pro.len(), 1);
        assert_eq!(pro[0].source, "PRO");
    }

    #[test]
    fn champion_detail_returns_matchups_and_synergies() {
        let snap = seed_snapshot();
        let detail = query_champion_detail(&snap, "16.24", 103, "MIDDLE", "GLOBAL_HIGH", 5);
        assert_eq!(detail.best_matchups[0].champ_id, 238);
        assert_eq!(detail.best_synergies[0].champ_id, 254);
    }

    #[test]
    fn champion_pool_detects_missing_ap_and_suggests_ap_pick() {
        let snap = seed_snapshot();
        let user_path = std::env::temp_dir().join(format!("lolcoach_pool_test_{}.db", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        let user = open_user_db(&user_path).expect("user db");
        user.execute(
            "INSERT INTO matches (match_id, queue_id, patch, game_creation, duration_sec, summary_json, immutable)
             VALUES ('LA1_1', 420, '16.24', 1000, 1800, ?1, 1)",
            params![r#"{"championId":238,"championName":"Zed","teamPosition":"MIDDLE","win":true,"kills":8,"deaths":2,"assists":4,"cs":200,"visionScore":25}"#],
        )
        .expect("insert match");

        let report = analyze_champion_pool(&user, &snap, "16.24", None, "MIDDLE", "equilibrado");
        let _ = std::fs::remove_file(&user_path);
        assert_eq!(report.coverage.ad, 1);
        assert_eq!(report.coverage.ap, 0);
        assert!(report.gaps.iter().any(|g| g.contains("AP")));
        assert_eq!(report.suggestions[0].champ_id, 103); // Ahri covers missing AP
    }
}
