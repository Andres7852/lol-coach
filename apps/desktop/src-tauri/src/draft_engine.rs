use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoringWeights {
    pub counter: f64,
    pub synergy: f64,
    pub meta: f64,
    pub personal: f64,
    pub comp_balance: f64,
    pub pseudo_count_m: f64,
}

impl Default for ScoringWeights {
    fn default() -> Self {
        Self {
            counter: 0.30,
            synergy: 0.18,
            meta: 0.22,
            personal: 0.22,
            comp_balance: 0.08,
            pseudo_count_m: 20.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftInput {
    pub target_role: String,
    pub patch: String,
    pub ally_picks: Vec<(i64, String)>,
    pub enemy_picks: Vec<(i64, String)>,
    pub banned_ids: Vec<i64>,
    pub personal_mastery: HashMap<i64, (i64, i64, i64)>, // champ_id -> (level, points, last_play_ms)
    pub personal_wr: HashMap<i64, (i64, i64)>,           // champ_id -> (games, wins)
    pub weights: ScoringWeights,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftCandidate {
    pub champ_id: i64,
    pub name: String,
    pub role: String,
    pub damage_hint: String,
    pub total_score: f64,
    pub counter_score: f64,
    pub synergy_score: f64,
    pub meta_score: f64,
    pub personal_score: f64,
    pub comp_balance_score: f64,
    pub confidence: String,
    pub sources: Vec<String>,
    pub games_sample: i64,
}

#[derive(Debug, Clone)]
struct ChampInfo {
    champ_id: i64,
    name: String,
    tags: Vec<String>,
    damage_hint: String,
    defense_stat: i64,
}

/// Empirical-Bayes smoothed winrate: (wins + m * prior) / (games + m).
pub fn smooth_winrate(wins: f64, games: f64, prior: f64, m: f64) -> f64 {
    if games <= 0.0 {
        return prior;
    }
    (wins + m * prior) / (games + m)
}

fn wr_to_score(wr: f64) -> f64 {
    // Maps 0.40..0.60 winrate linearly onto 0..100 (0.50 -> 50.0)
    ((wr - 0.50) * 500.0 + 50.0).clamp(0.0, 100.0)
}

fn confidence_label(games: i64) -> &'static str {
    if games >= 50 {
        "high"
    } else if games >= 15 {
        "medium"
    } else {
        "low"
    }
}

fn load_champions(conn: &Connection) -> HashMap<i64, ChampInfo> {
    let mut map = HashMap::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT champ_id, name, tags_json, damage_hint, defense_stat FROM champions",
    ) else {
        return map;
    };
    if let Ok(rows) = stmt.query_map([], |r| {
        let tags_raw: String = r.get(2)?;
        let tags: Vec<String> = serde_json::from_str(&tags_raw).unwrap_or_default();
        Ok(ChampInfo {
            champ_id: r.get(0)?,
            name: r.get(1)?,
            tags,
            damage_hint: r.get(3)?,
            defense_stat: r.get(4)?,
        })
    }) {
        for ch in rows.flatten() {
            map.insert(ch.champ_id, ch);
        }
    }
    map
}

fn query_wr(
    conn: &Connection,
    sql: &str,
    p1: &str,
    p2: i64,
    p3: &str,
    p4: i64,
) -> (i64, i64) {
    conn.query_row(sql, params![p1, p2, p3, p4], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })
    .optional()
    .ok()
    .flatten()
    .unwrap_or((0, 0))
}

fn compute_comp_balance(candidate: &ChampInfo, allies: &[&ChampInfo]) -> f64 {
    let mut ap_count = 0usize;
    let mut ad_count = 0usize;
    let mut has_frontline = false;
    for a in allies {
        match a.damage_hint.as_str() {
            "AP" => ap_count += 1,
            "AD" => ad_count += 1,
            _ => {}
        }
        if a.defense_stat >= 7 || a.tags.iter().any(|t| t == "Tank" || t == "Fighter") {
            has_frontline = true;
        }
    }

    let mut score: f64 = 50.0;
    if candidate.damage_hint == "AP" && ap_count == 0 && ad_count >= 2 {
        score += 25.0;
    } else if candidate.damage_hint == "AD" && ad_count == 0 && ap_count >= 2 {
        score += 25.0;
    } else if candidate.damage_hint == "AP" && ap_count >= 3 {
        score -= 20.0;
    } else if candidate.damage_hint == "AD" && ad_count >= 3 {
        score -= 20.0;
    }

    let cand_frontline = candidate.defense_stat >= 7
        || candidate.tags.iter().any(|t| t == "Tank" || t == "Fighter");
    if !has_frontline && cand_frontline && allies.len() >= 2 {
        score += 20.0;
    }
    score.clamp(0.0, 100.0)
}

fn compute_personal_score(
    champ_id: i64,
    mastery: &HashMap<i64, (i64, i64, i64)>,
    personal_wr: &HashMap<i64, (i64, i64)>,
    m: f64,
) -> (f64, bool) {
    let mut has_data = false;
    let mastery_component = match mastery.get(&champ_id) {
        Some(&(level, points, _)) if points > 0 => {
            has_data = true;
            let pts_norm = ((points as f64 + 1.0).ln() / (250_000.0f64).ln()).clamp(0.0, 1.0);
            let lvl_norm = (level as f64 / 10.0).clamp(0.0, 1.0);
            (pts_norm * 0.75 + lvl_norm * 0.25) * 100.0
        }
        _ => 35.0,
    };
    let wr_component = match personal_wr.get(&champ_id) {
        Some(&(games, wins)) if games > 0 => {
            has_data = true;
            wr_to_score(smooth_winrate(wins as f64, games as f64, 0.50, m * 0.5))
        }
        _ => 50.0,
    };
    (mastery_component * 0.55 + wr_component * 0.45, has_data)
}

pub fn recommend_draft(conn: &Connection, input: &DraftInput) -> Vec<DraftCandidate> {
    let champs = load_champions(conn);
    let mut excluded: HashSet<i64> = input.banned_ids.iter().copied().collect();
    for &(cid, _) in &input.ally_picks {
        if cid > 0 {
            excluded.insert(cid);
        }
    }
    for &(cid, _) in &input.enemy_picks {
        if cid > 0 {
            excluded.insert(cid);
        }
    }

    let ally_infos: Vec<&ChampInfo> = input
        .ally_picks
        .iter()
        .filter_map(|(cid, _)| champs.get(cid))
        .collect();

    // Load candidate pool stats for the target role (SoloQ high-Elo KR/EUW1/NA1 + LA1 + Pro).
    // Prefer GLOBAL_HIGH (KR/EUW1/NA1 Master+) and Pro for meta strength; keep LA1 only when global sample is absent.
    let mut role_stats: HashMap<i64, (i64, i64, i64, i64)> = HashMap::new(); // (sq_g, sq_w, pro_g, pro_w)
    let mut global_seen: HashSet<i64> = HashSet::new();
    let mut total_role_games = 0i64;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT champ_id, source, region_group, SUM(games), SUM(wins)
         FROM champion_role_stats
         WHERE role = ?1 AND (patch = ?2 OR source = 'pro')
         GROUP BY champ_id, source, region_group
         ORDER BY CASE region_group WHEN 'GLOBAL_HIGH' THEN 0 WHEN 'PRO' THEN 1 ELSE 2 END",
    ) {
        if let Ok(rows) = stmt.query_map(params![input.target_role, input.patch], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        }) {
            for (cid, src, rgroup, g, w) in rows.flatten() {
                if g <= 0 {
                    continue;
                }
                total_role_games += g;
                if src == "pro" {
                    let entry = role_stats.entry(cid).or_insert((0, 0, 0, 0));
                    entry.2 += g;
                    entry.3 += w;
                } else if rgroup == "GLOBAL_HIGH" {
                    global_seen.insert(cid);
                    let entry = role_stats.entry(cid).or_insert((0, 0, 0, 0));
                    entry.0 += g;
                    entry.1 += w;
                } else if !global_seen.contains(&cid) {
                    let entry = role_stats.entry(cid).or_insert((0, 0, 0, 0));
                    entry.0 += g;
                    entry.1 += w;
                }
            }
        }
    }

    // Filter out tiny-sample off-meta/cheese picks (e.g. 1-2 game Jhin/Fiora jungle)
    // once the snapshot has a meaningful pool, unless the user genuinely mains them.
    let min_role_games = if total_role_games >= 150 {
        ((total_role_games as f64) * 0.006).round().clamp(5.0, 18.0) as i64
    } else {
        1
    };

    let m = input.weights.pseudo_count_m.max(1.0);
    let mut candidates = Vec::new();

    for (cid, (sq_g, sq_w, pro_g, pro_w)) in role_stats {
        if excluded.contains(&cid) {
            continue;
        }
        let Some(info) = champs.get(&cid) else {
            continue;
        };
        let is_user_main = input
            .personal_mastery
            .get(&cid)
            .map(|&(_, pts, _)| pts >= 25_000)
            .unwrap_or(false)
            || input
                .personal_wr
                .get(&cid)
                .map(|&(pg, _)| pg >= 5)
                .unwrap_or(false);
        if (sq_g + pro_g) < min_role_games && !is_user_main {
            continue;
        }

        let mut sources = Vec::new();
        if sq_g > 0 {
            sources.push("High-Elo".to_string());
        }
        if pro_g > 0 {
            sources.push("Pro".to_string());
        }

        let meta_m = (m * 2.0).max(40.0);
        let sq_wr = smooth_winrate(sq_w as f64, sq_g as f64, 0.50, meta_m);
        let pro_wr = smooth_winrate(pro_w as f64, pro_g as f64, 0.50, meta_m);
        let blended_meta_wr = if sq_g > 0 && pro_g > 0 {
            sq_wr * 0.72 + pro_wr * 0.28
        } else if sq_g > 0 {
            sq_wr
        } else {
            pro_wr
        };
        // Logarithmic presence bonus rewards proven meta staples (50-200+ games) over low-sample flukes.
        let total_champ_games = (sq_g + pro_g) as f64;
        let presence_bonus = ((1.0 + total_champ_games).ln() / (1.0 + 180.0f64).ln()).clamp(0.0, 1.0) * 14.0;
        let meta_score = (wr_to_score(blended_meta_wr) + presence_bonus).clamp(0.0, 100.0);

        // Counter score against revealed enemies (includes both current-patch SoloQ and Pro matchups).
        let mut counter_num = 0.0;
        let mut counter_den = 0.0;
        let mut matchup_games = 0i64;
        for &(enemy_cid, ref enemy_role) in &input.enemy_picks {
            if enemy_cid <= 0 {
                continue;
            }
            let (g, w) = query_wr(
                conn,
                "SELECT SUM(games), SUM(wins) FROM matchup_stats
                 WHERE (patch = ?1 OR source = 'pro') AND champ_id = ?2 AND role = ?3 AND enemy_champ_id = ?4",
                &input.patch,
                cid,
                &input.target_role,
                enemy_cid,
            );
            let lane_weight = if *enemy_role == input.target_role {
                2.2
            } else {
                1.0
            };
            let sm_wr = smooth_winrate(w as f64, g as f64, 0.50, m);
            counter_num += wr_to_score(sm_wr) * lane_weight;
            counter_den += lane_weight;
            matchup_games += g;
        }
        let counter_score = if counter_den > 0.0 {
            counter_num / counter_den
        } else {
            50.0
        };

        // Synergy score with revealed allies (includes both current-patch SoloQ and Pro synergies).
        let mut syn_num = 0.0;
        let mut syn_den = 0.0;
        for &(ally_cid, _) in &input.ally_picks {
            if ally_cid <= 0 {
                continue;
            }
            let (a, b) = if cid <= ally_cid {
                (cid, ally_cid)
            } else {
                (ally_cid, cid)
            };
            let (g, w): (i64, i64) = conn
                .query_row(
                    "SELECT SUM(games), SUM(wins) FROM synergy_stats
                     WHERE (patch = ?1 OR source = 'pro') AND champ_a = ?2 AND champ_b = ?3",
                    params![input.patch, a, b],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .ok()
                .flatten()
                .unwrap_or((0, 0));
            let sm_wr = smooth_winrate(w as f64, g as f64, 0.50, m);
            syn_num += wr_to_score(sm_wr);
            syn_den += 1.0;
        }
        let synergy_score = if syn_den > 0.0 {
            syn_num / syn_den
        } else {
            50.0
        };

        let (personal_score, has_personal) =
            compute_personal_score(cid, &input.personal_mastery, &input.personal_wr, m);
        if has_personal {
            sources.push("Personal".to_string());
        }

        let comp_balance_score = compute_comp_balance(info, &ally_infos);
        let w = &input.weights;
        let total = (counter_score * w.counter
            + synergy_score * w.synergy
            + meta_score * w.meta
            + personal_score * w.personal
            + comp_balance_score * w.comp_balance)
            .clamp(0.0, 100.0);

        let games_sample = sq_g + pro_g + matchup_games;
        candidates.push(DraftCandidate {
            champ_id: cid,
            name: info.name.clone(),
            role: input.target_role.clone(),
            damage_hint: info.damage_hint.clone(),
            total_score: (total * 10.0).round() / 10.0,
            counter_score: (counter_score * 10.0).round() / 10.0,
            synergy_score: (synergy_score * 10.0).round() / 10.0,
            meta_score: (meta_score * 10.0).round() / 10.0,
            personal_score: (personal_score * 10.0).round() / 10.0,
            comp_balance_score: (comp_balance_score * 10.0).round() / 10.0,
            confidence: confidence_label(games_sample).to_string(),
            sources,
            games_sample,
        });
    }

    candidates.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    candidates.truncate(input.limit.max(1));
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_snapshot() -> Connection {
        let conn = Connection::open_in_memory().expect("open");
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
            INSERT INTO champions VALUES (103,'Ahri','Ahri','','["Mage"]','AP',3,8,4,'');
            INSERT INTO champions VALUES (61,'Orianna','Orianna','','["Mage"]','AP',4,7,3,'');
            INSERT INTO champions VALUES (777,'Yone','Yone','','["Fighter"]','AD',8,4,4,'');
            INSERT INTO champion_role_stats VALUES ('16.1','GLOBAL_HIGH','MIDDLE','MASTER+',103,'soloq',120,68,120,10);
            INSERT INTO champion_role_stats VALUES ('16.1','GLOBAL_HIGH','MIDDLE','MASTER+',777,'soloq',1,1,1,0);
            INSERT INTO matchup_stats VALUES ('16.1','GLOBAL_HIGH',103,'MIDDLE',61,'MIDDLE','soloq',40,26,300,8);
            "#,
        )
        .expect("seed");
        conn
    }

    #[test]
    fn empirical_bayes_prevents_one_game_fluke_from_beating_proven_pick() {
        let conn = setup_snapshot();
        let mut mastery = HashMap::new();
        mastery.insert(103, (9, 140_000, 100));
        let input = DraftInput {
            target_role: "MIDDLE".into(),
            patch: "16.1".into(),
            ally_picks: vec![],
            enemy_picks: vec![(61, "MIDDLE".into())],
            banned_ids: vec![],
            personal_mastery: mastery,
            personal_wr: HashMap::new(),
            weights: ScoringWeights::default(),
            limit: 5,
        };
        let recs = recommend_draft(&conn, &input);
        assert_eq!(recs[0].champ_id, 103);
        assert_eq!(recs[0].confidence, "high");
        assert!(recs[0].sources.contains(&"Personal".to_string()));
        assert!(recs[0].sources.contains(&"High-Elo".to_string()));
        assert!(!recs.iter().any(|c| c.champ_id == 61)); // already picked by enemy
    }

    #[test]
    fn filters_low_sample_offmeta_and_includes_cross_patch_pro_matchups() {
        let conn = setup_snapshot();
        conn.execute_batch(
            r#"
            INSERT INTO champions VALUES (202,'Jhin','Jhin','','["Marksman"]','AD',9,2,2,'');
            INSERT INTO champion_role_stats VALUES ('16.1','GLOBAL_HIGH','MIDDLE','MASTER+',202,'soloq',1,1,1,0);
            INSERT INTO champion_role_stats VALUES ('16.1','GLOBAL_HIGH','MIDDLE','MASTER+',103,'soloq',80,44,80,5);
            INSERT INTO matchup_stats VALUES ('26.20','PRO',103,'MIDDLE',61,'MIDDLE','pro',20,16,200,5);
            "#,
        )
        .expect("seed extra");

        let input = DraftInput {
            target_role: "MIDDLE".into(),
            patch: "16.1".into(),
            ally_picks: vec![],
            enemy_picks: vec![(61, "MIDDLE".into())],
            banned_ids: vec![],
            personal_mastery: HashMap::new(),
            personal_wr: HashMap::new(),
            weights: ScoringWeights::default(),
            limit: 5,
        };
        let recs = recommend_draft(&conn, &input);
        assert!(recs.iter().any(|c| c.champ_id == 103));
        // Off-meta 1-game Jhin should be filtered out once role pool >= 150 games.
        assert!(!recs.iter().any(|c| c.champ_id == 202));
        let ahri = recs.iter().find(|c| c.champ_id == 103).expect("ahri");
        // Cross-patch pro matchup (20 games, 16 wins) must raise counter sample >= 60.
        assert!(ahri.games_sample >= 260);
    }
}
