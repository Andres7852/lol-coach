use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DynamicBuildRecommendation {
    pub champ_id: i64,
    pub role: String,
    pub enemy_champ_id: i64,
    pub source_scope: String,
    pub games: i64,
    pub winrate: f64,
    pub rune_pages_json: String,
    pub spells_json: String,
    pub core_items_json: String,
    pub situational_items_json: String,
    pub situational_notes: Vec<String>,
}

/// Evaluates enemy team traits to emit crisp situational build tips in Spanish.
pub fn compute_situational_notes(conn: &Connection, enemy_champ_ids: &[i64]) -> Vec<String> {
    let mut ap_count = 0usize;
    let mut ad_count = 0usize;
    let mut tank_count = 0usize;

    for &cid in enemy_champ_ids {
        if cid <= 0 {
            continue;
        }
        let row: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT damage_hint, tags_json, defense_stat FROM champions WHERE champ_id = ?1",
                [cid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((dmg, tags_raw, def)) = row else {
            continue;
        };
        match dmg.as_str() {
            "AP" => ap_count += 1,
            "AD" => ad_count += 1,
            _ => {}
        }
        if def >= 7 || tags_raw.contains("Tank") {
            tank_count += 1;
        }
    }

    let mut notes = Vec::new();
    if ap_count >= 3 {
        notes.push("Rival muy cargado a AP: prioriza Botas de Mercurio o resistencia mágica temprana.".into());
    } else if ad_count >= 3 {
        notes.push("Rival muy cargado a AD: prioriza Tabis (Punteras de Acero) o armadura.".into());
    }
    if tank_count >= 2 {
        notes.push("Varios tanques/frontline rivales: planea penetración porcentual (% pen / daño por vida máxima).".into());
    }
    notes
}

pub fn recommend_build(
    conn: &Connection,
    patch: &str,
    champ_id: i64,
    role: &str,
    lane_enemy_id: Option<i64>,
    enemy_team_ids: &[i64],
    min_matchup_games: i64,
) -> Option<DynamicBuildRecommendation> {
    let query_row = |enemy_id: i64| -> Option<(String, String, String, String, i64, i64)> {
        conn.query_row(
            "SELECT rune_pages_json, spells_json, core_items_json, situational_items_json, games, wins
             FROM recommended_builds
             WHERE patch = ?1 AND region_group = 'GLOBAL_HIGH'
               AND champ_id = ?2 AND role = ?3 AND enemy_champ_id = ?4",
            params![patch, champ_id, role, enemy_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()
    };

    let (chosen_enemy, scope, row) = if let Some(eid) = lane_enemy_id {
        match query_row(eid) {
            Some(r) if r.4 >= min_matchup_games => (eid, "Matchup específico (KR/EUW Master+)", r),
            _ => (0, "General por rol (KR/EUW Master+)", query_row(0)?),
        }
    } else {
        (0, "General por rol (KR/EUW Master+)", query_row(0)?)
    };

    let winrate = if row.4 > 0 {
        ((row.5 as f64 / row.4 as f64) * 1000.0).round() / 10.0
    } else {
        50.0
    };

    Some(DynamicBuildRecommendation {
        champ_id,
        role: role.to_string(),
        enemy_champ_id: chosen_enemy,
        source_scope: scope.to_string(),
        games: row.4,
        winrate,
        rune_pages_json: row.0,
        spells_json: row.1,
        core_items_json: row.2,
        situational_items_json: row.3,
        situational_notes: compute_situational_notes(conn, enemy_team_ids),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_back_when_matchup_sample_is_low_and_flags_ap_and_tanks() {
        let conn = Connection::open_in_memory().expect("open");
        conn.execute_batch(
            r#"
            CREATE TABLE champions (
                champ_id INTEGER PRIMARY KEY, key_name TEXT, name TEXT, title TEXT,
                tags_json TEXT, damage_hint TEXT, attack_stat INTEGER, magic_stat INTEGER,
                defense_stat INTEGER, icon_url TEXT
            );
            CREATE TABLE recommended_builds (
                patch TEXT, region_group TEXT, champ_id INTEGER, role TEXT, enemy_champ_id INTEGER,
                rune_pages_json TEXT, spells_json TEXT, core_items_json TEXT,
                situational_items_json TEXT, games INTEGER, wins INTEGER
            );
            INSERT INTO champions VALUES (1,'AP1','AP1','','["Mage"]','AP',2,8,3,'');
            INSERT INTO champions VALUES (2,'AP2','AP2','','["Tank","Mage"]','AP',2,7,8,'');
            INSERT INTO champions VALUES (3,'AP3','AP3','','["Tank"]','AP',2,6,9,'');
            INSERT INTO recommended_builds VALUES ('16.1','GLOBAL_HIGH',103,'MIDDLE',0,'[]','[]','[]','[]',80,44);
            INSERT INTO recommended_builds VALUES ('16.1','GLOBAL_HIGH',103,'MIDDLE',1,'[]','[]','[]','[]',3,2);
            "#,
        )
        .expect("seed");

        let rec = recommend_build(&conn, "16.1", 103, "MIDDLE", Some(1), &[1, 2, 3], 15)
            .expect("build");
        assert_eq!(rec.enemy_champ_id, 0);
        assert_eq!(rec.winrate, 55.0);
        assert!(rec.situational_notes.iter().any(|n| n.contains("AP")));
        assert!(rec.situational_notes.iter().any(|n| n.contains("tanques")));
    }
}
