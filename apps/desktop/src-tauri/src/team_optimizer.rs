use crate::draft_engine::{recommend_draft, DraftInput, ScoringWeights};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PremadeSlot {
    pub riot_id: String,
    pub role: String,
    pub mastery: HashMap<i64, (i64, i64, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamPickAssignment {
    pub riot_id: String,
    pub role: String,
    pub champ_id: i64,
    pub champ_name: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamDraftPlan {
    pub total_score: f64,
    pub assignments: Vec<TeamPickAssignment>,
}

/// Evaluates top distinct champion assignments across ≥2 premade Flex/Clash friends.
pub fn optimize_premade_picks(
    conn: &Connection,
    patch: &str,
    friends: &[PremadeSlot],
    fixed_allies: &[(i64, String)],
    enemies: &[(i64, String)],
    banned_ids: &[i64],
    limit_plans: usize,
) -> Vec<TeamDraftPlan> {
    if friends.len() < 2 {
        return Vec::new();
    }

    let mut per_friend_candidates = Vec::new();
    for friend in friends {
        let input = DraftInput {
            target_role: friend.role.clone(),
            patch: patch.to_string(),
            ally_picks: fixed_allies.to_vec(),
            enemy_picks: enemies.to_vec(),
            banned_ids: banned_ids.to_vec(),
            personal_mastery: friend.mastery.clone(),
            personal_wr: HashMap::new(),
            weights: ScoringWeights::default(),
            limit: 4,
        };
        let recs = recommend_draft(conn, &input);
        if recs.is_empty() {
            return Vec::new();
        }
        per_friend_candidates.push((friend, recs));
    }

    let mut plans: Vec<TeamDraftPlan> = Vec::new();
    let mut current: Vec<TeamPickAssignment> = Vec::new();
    let mut used: HashSet<i64> = HashSet::new();

    fn backtrack(
        idx: usize,
        per_friend: &[(
            &PremadeSlot,
            Vec<crate::draft_engine::DraftCandidate>,
        )],
        used: &mut HashSet<i64>,
        current: &mut Vec<TeamPickAssignment>,
        plans: &mut Vec<TeamDraftPlan>,
    ) {
        if plans.len() >= 120 {
            return;
        }
        if idx == per_friend.len() {
            let sum: f64 = current.iter().map(|a| a.score).sum();
            plans.push(TeamDraftPlan {
                total_score: ((sum / current.len() as f64) * 10.0).round() / 10.0,
                assignments: current.clone(),
            });
            return;
        }
        let (friend, cands) = &per_friend[idx];
        for c in cands {
            if used.contains(&c.champ_id) {
                continue;
            }
            used.insert(c.champ_id);
            current.push(TeamPickAssignment {
                riot_id: friend.riot_id.clone(),
                role: friend.role.clone(),
                champ_id: c.champ_id,
                champ_name: c.name.clone(),
                score: c.total_score,
            });
            backtrack(idx + 1, per_friend, used, current, plans);
            current.pop();
            used.remove(&c.champ_id);
        }
    }

    backtrack(0, &per_friend_candidates, &mut used, &mut current, &mut plans);
    plans.sort_by(|a, b| {
        b.total_score
            .partial_cmp(&a.total_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    plans.truncate(limit_plans.max(1));
    plans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_empty_for_single_player_and_distinct_picks_for_duo() {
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
            INSERT INTO champions VALUES (254,'Vi','Vi','','["Fighter"]','AD',8,3,6,'');
            INSERT INTO champions VALUES (61,'Orianna','Orianna','','["Mage"]','AP',4,7,3,'');
            INSERT INTO champion_role_stats VALUES ('16.1','GLOBAL_HIGH','MIDDLE','MASTER+',103,'soloq',50,28,50,5);
            INSERT INTO champion_role_stats VALUES ('16.1','GLOBAL_HIGH','JUNGLE','MASTER+',254,'soloq',50,27,50,5);
            "#,
        )
        .expect("seed");

        assert!(optimize_premade_picks(
            &conn,
            "16.1",
            &[PremadeSlot {
                riot_id: "Solo#LAN".into(),
                role: "MIDDLE".into(),
                mastery: HashMap::new(),
            }],
            &[],
            &[],
            &[],
            3
        )
        .is_empty());

        let plans = optimize_premade_picks(
            &conn,
            "16.1",
            &[
                PremadeSlot {
                    riot_id: "Me#LAN".into(),
                    role: "MIDDLE".into(),
                    mastery: HashMap::new(),
                },
                PremadeSlot {
                    riot_id: "Friend#LAN".into(),
                    role: "JUNGLE".into(),
                    mastery: HashMap::new(),
                },
            ],
            &[],
            &[],
            &[],
            3,
        );
        assert!(!plans.is_empty());
        assert_ne!(
            plans[0].assignments[0].champ_id,
            plans[0].assignments[1].champ_id
        );
    }
}
