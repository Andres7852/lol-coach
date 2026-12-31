use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunePageOption {
    pub primary_style: i64,
    pub secondary_style: i64,
    pub primary_perks: Vec<i64>,
    pub secondary_perks: Vec<i64>,
    pub stat_perks: Vec<i64>,
    pub games: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOption {
    pub option_index: usize,
    pub label: String,
    pub source_scope: String,
    pub games: i64,
    pub winrate: f64,
    pub runes: Option<RunePageOption>,
    pub spells: Vec<i64>,
    pub core_items: Vec<i64>,
    pub situational_items: Vec<i64>,
}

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
    pub options: Vec<BuildOption>,
}

fn parse_rune_pages(raw: &str) -> Vec<RunePageOption> {
    let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|entry| {
            let r = entry.get("runes")?;
            let primary_style = r.get("primary_style")?.as_i64()?;
            let secondary_style = r.get("secondary_style")?.as_i64()?;
            let vec_i64 = |k: &str| -> Vec<i64> {
                r.get(k)
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
                    .unwrap_or_default()
            };
            Some(RunePageOption {
                primary_style,
                secondary_style,
                primary_perks: vec_i64("primary_perks"),
                secondary_perks: vec_i64("secondary_perks"),
                stat_perks: vec_i64("stat_perks"),
                games: entry.get("games").and_then(|v| v.as_i64()).unwrap_or(0),
            })
        })
        .collect()
}

fn parse_id_lists(raw: &str, key: &str) -> Vec<Vec<i64>> {
    let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|entry| {
            let ids = entry
                .get(key)?
                .as_array()?
                .iter()
                .filter_map(|x| x.as_i64())
                .filter(|&id| id > 0)
                .collect::<Vec<_>>();
            if ids.is_empty() {
                None
            } else {
                Some(ids)
            }
        })
        .collect()
}

fn build_options_from_row(
    label_prefix: &str,
    scope: &str,
    games: i64,
    winrate: f64,
    runes_raw: &str,
    spells_raw: &str,
    core_raw: &str,
    sit_raw: &str,
) -> Vec<BuildOption> {
    let rune_list = parse_rune_pages(runes_raw);
    let spell_list = parse_id_lists(spells_raw, "spells");
    let core_list = parse_id_lists(core_raw, "items");
    let sit_list = parse_id_lists(sit_raw, "items");

    let count = rune_list
        .len()
        .max(core_list.len())
        .max(spell_list.len())
        .clamp(0, 3);
    if count == 0 {
        return Vec::new();
    }

    let names = ["Más popular (Meta)", "Variante agresiva / Flex", "Opción situacional"];
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let runes = rune_list.get(i).or_else(|| rune_list.first()).cloned();
        let spells = spell_list
            .get(i)
            .or_else(|| spell_list.first())
            .cloned()
            .unwrap_or_default();
        let core_items = core_list
            .get(i)
            .or_else(|| core_list.first())
            .cloned()
            .unwrap_or_default();
        let situational_items = sit_list
            .get(i)
            .or_else(|| sit_list.first())
            .cloned()
            .unwrap_or_default();
        let label = if label_prefix.is_empty() {
            names.get(i).copied().unwrap_or("Alternativa").to_string()
        } else if i == 0 {
            label_prefix.to_string()
        } else {
            names.get(i).copied().unwrap_or("Alternativa").to_string()
        };
        out.push(BuildOption {
            option_index: i + 1,
            label,
            source_scope: scope.to_string(),
            games: runes.as_ref().map(|r| r.games).filter(|&g| g > 0).unwrap_or(games),
            winrate,
            runes,
            spells,
            core_items,
            situational_items,
        });
    }
    out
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
    let query_row = |rgroup: &str, enemy_id: i64| -> Option<(String, String, String, String, i64, i64)> {
        conn.query_row(
            "SELECT rune_pages_json, spells_json, core_items_json, situational_items_json, games, wins
             FROM recommended_builds
             WHERE patch = ?1 AND region_group = ?2
               AND champ_id = ?3 AND role = ?4 AND enemy_champ_id = ?5",
            params![patch, rgroup, champ_id, role, enemy_id],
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

    // Prefer GLOBAL_HIGH (KR/EUW1 Master+); fall back to LA1 if global snapshot lacks this pick.
    let (chosen_enemy, scope, row) = if let Some(eid) = lane_enemy_id {
        match query_row("GLOBAL_HIGH", eid) {
            Some(r) if r.4 >= min_matchup_games => (eid, "Matchup específico (KR/EUW Master+)", r),
            _ => match query_row("GLOBAL_HIGH", 0) {
                Some(r) => (0, "General por rol (KR/EUW Master+)", r),
                None => (0, "Regional (LA1)", query_row("LA1", 0)?),
            },
        }
    } else {
        match query_row("GLOBAL_HIGH", 0) {
            Some(r) => (0, "General por rol (KR/EUW Master+)", r),
            None => (0, "Regional (LA1)", query_row("LA1", 0)?),
        }
    };

    let winrate = if row.4 > 0 {
        ((row.5 as f64 / row.4 as f64) * 1000.0).round() / 10.0
    } else {
        50.0
    };

    let mut options = build_options_from_row(
        if chosen_enemy > 0 { "Top vs Matchup" } else { "Más popular (KR/EUW)" },
        scope,
        row.4,
        winrate,
        &row.0,
        &row.1,
        &row.2,
        &row.3,
    );

    // If matchup was used as primary, append up to 2 general KR/EUW variants to fill 3 total options.
    if chosen_enemy > 0 && options.len() < 3 {
        if let Some(gen) = query_row("GLOBAL_HIGH", 0) {
            let gen_wr = if gen.4 > 0 {
                ((gen.5 as f64 / gen.4 as f64) * 1000.0).round() / 10.0
            } else {
                50.0
            };
            let extra = build_options_from_row(
                "Meta general (KR/EUW)",
                "General por rol (KR/EUW Master+)",
                gen.4,
                gen_wr,
                &gen.0,
                &gen.1,
                &gen.2,
                &gen.3,
            );
            for mut opt in extra {
                if options.len() >= 3 {
                    break;
                }
                opt.option_index = options.len() + 1;
                options.push(opt);
            }
        }
    }

    // Pad with LA1 variant if we still have fewer than 3 options.
    if options.len() < 3 && scope != "Regional (LA1)" {
        if let Some(la) = query_row("LA1", 0) {
            let la_wr = if la.4 > 0 {
                ((la.5 as f64 / la.4 as f64) * 1000.0).round() / 10.0
            } else {
                50.0
            };
            let extra = build_options_from_row("Variante LAN (LA1)", "Regional (LA1)", la.4, la_wr, &la.0, &la.1, &la.2, &la.3);
            if let Some(mut first) = extra.into_iter().next() {
                first.option_index = options.len() + 1;
                options.push(first);
            }
        }
    }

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
        options,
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
            INSERT INTO recommended_builds VALUES (
                '16.1','GLOBAL_HIGH',103,'MIDDLE',0,
                '[{"runes":{"primary_style":8100,"secondary_style":8200,"primary_perks":[8112],"secondary_perks":[8226],"stat_perks":[5008]},"games":50},{"runes":{"primary_style":8200,"secondary_style":8300,"primary_perks":[8229],"secondary_perks":[8347],"stat_perks":[5008]},"games":30}]',
                '[{"spells":[4,14],"games":80}]',
                '[{"items":[6655,3020,3089],"games":40},{"items":[4645,3020,3157],"games":20}]',
                '[{"items":[3135],"games":10}]',
                80,44
            );
            INSERT INTO recommended_builds VALUES ('16.1','GLOBAL_HIGH',103,'MIDDLE',1,'[]','[]','[]','[]',3,2);
            "#,
        )
        .expect("seed");

        let rec = recommend_build(&conn, "16.1", 103, "MIDDLE", Some(1), &[1, 2, 3], 15)
            .expect("build");
        assert_eq!(rec.enemy_champ_id, 0);
        assert_eq!(rec.winrate, 55.0);
        assert_eq!(rec.options.len(), 2);
        assert_eq!(rec.options[0].core_items, vec![6655, 3020, 3089]);
        assert!(rec.situational_notes.iter().any(|n| n.contains("AP")));
        assert!(rec.situational_notes.iter().any(|n| n.contains("tanques")));
    }
}
