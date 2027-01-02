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
    #[serde(default)]
    pub wins: Option<i64>,
}

#[derive(Debug, Clone)]
struct IdListVariant {
    ids: Vec<i64>,
    games: i64,
    wins: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlternateItemHint {
    pub item_id: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOption {
    pub option_index: usize,
    pub label: String,
    pub archetype: String,
    pub source_scope: String,
    pub games: i64,
    pub winrate: f64,
    pub wpa_delta: f64,
    pub rune_note: Option<String>,
    pub runes: Option<RunePageOption>,
    pub spells: Vec<i64>,
    pub starting_items: Vec<i64>,
    pub core_items: Vec<i64>,
    pub alternate_items: Vec<AlternateItemHint>,
    pub potions_optionals: Vec<i64>,
    pub situational_items: Vec<i64>,
    pub skill_order: Option<String>,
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

#[derive(Debug, Clone)]
struct ChampProfile {
    damage_hint: String,
    tags: String,
    defense_stat: i64,
}

fn load_champ_profile(conn: &Connection, champ_id: i64) -> Option<ChampProfile> {
    conn.query_row(
        "SELECT damage_hint, tags_json, defense_stat FROM champions WHERE champ_id = ?1",
        [champ_id],
        |r| {
            Ok(ChampProfile {
                damage_hint: r.get(0)?,
                tags: r.get(1)?,
                defense_stat: r.get(2)?,
            })
        },
    )
    .optional()
    .ok()
    .flatten()
}

fn is_ap_champ(profile: Option<&ChampProfile>) -> bool {
    profile.map(|p| p.damage_hint == "AP").unwrap_or(false)
}

fn default_starting_items(role: &str, profile: Option<&ChampProfile>) -> Vec<i64> {
    match role {
        "JUNGLE" => vec![1102, 2003],        // Gustwalker Hatchling + Health Potion
        "UTILITY" => vec![3865, 2003, 2003], // World Atlas + 2 Health Potions
        "BOTTOM" => vec![1055, 2003],        // Doran's Blade + Health Potion
        _ => {
            if is_ap_champ(profile) {
                vec![1056, 2003, 2003] // Doran's Ring + 2 Health Potions
            } else {
                vec![1055, 2003] // Doran's Blade + Health Potion
            }
        }
    }
}

fn default_potions_optionals(role: &str, profile: Option<&ChampProfile>) -> Vec<i64> {
    let mut items = vec![2003, 2031, 2055]; // Health Potion, Refillable, Control Ward
    if is_ap_champ(profile) {
        items.push(2139); // Elixir of Sorcery
        if role != "UTILITY" {
            items.push(1082); // Dark Seal
        }
    } else {
        items.push(2140); // Elixir of Wrath
        items.push(2138); // Elixir of Iron
        if role == "BOTTOM" || role == "TOP" {
            items.push(1083); // Cull
        }
    }
    items
}

fn build_counter_alternate_items(
    conn: &Connection,
    my_profile: Option<&ChampProfile>,
    enemy_champ_ids: &[i64],
    base_situational: &[i64],
    core_items: &[i64],
) -> Vec<AlternateItemHint> {
    let mut hints: Vec<AlternateItemHint> = Vec::new();
    let mut seen: std::collections::HashSet<i64> = core_items.iter().copied().collect();
    let ap_user = is_ap_champ(my_profile);

    let mut push_hint = |id: i64, reason: String| {
        if id > 0 && seen.insert(id) {
            hints.push(AlternateItemHint { item_id: id, reason });
        }
    };

    let mut ap_enemies: Vec<String> = Vec::new();
    let mut ad_enemies: Vec<String> = Vec::new();
    let mut tank_enemies: Vec<String> = Vec::new();
    let mut assassin_enemies: Vec<String> = Vec::new();

    for &cid in enemy_champ_ids {
        if cid <= 0 {
            continue;
        }
        let row: Option<(String, String, String, i64)> = conn
            .query_row(
                "SELECT name, damage_hint, tags_json, defense_stat FROM champions WHERE champ_id = ?1",
                [cid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .ok()
            .flatten();
        let Some((name, dmg, tags, def)) = row else {
            continue;
        };
        if dmg == "AP" {
            ap_enemies.push(name.clone());
        } else if dmg == "AD" {
            ad_enemies.push(name.clone());
        }
        if def >= 7 || tags.contains("Tank") {
            tank_enemies.push(name.clone());
        }
        if tags.contains("Assassin") {
            assassin_enemies.push(name);
        }
    }

    // Enemy-specific counter items tailored to AP vs AD champion class.
    if !tank_enemies.is_empty() {
        let who = tank_enemies.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
        if ap_user {
            push_hint(3135, format!("Penetración mágica vs tanques ({who})"));
            push_hint(6653, format!("Daño por vida máxima vs {who}"));
        } else {
            push_hint(3036, format!("Penetración armadura vs tanques ({who})"));
            push_hint(3153, format!("Daño por vida máxima vs {who}"));
        }
    }
    if ap_enemies.len() >= 2 {
        let who = ap_enemies.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
        if ap_user {
            push_hint(3102, format!("Escudo anti-hechizo/MR vs AP ({who})"));
        } else {
            push_hint(3156, format!("Resistencia mágica + escudo vs AP ({who})"));
            push_hint(3091, format!("Velocidad de ataque + MR vs AP ({who})"));
        }
    }
    if ad_enemies.len() >= 2 || !assassin_enemies.is_empty() {
        let who = if !assassin_enemies.is_empty() {
            assassin_enemies.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
        } else {
            ad_enemies.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
        };
        if ap_user {
            push_hint(3157, format!("Zhonya para evitar burst de {who}"));
        } else {
            push_hint(3026, format!("Ángel Guardián vs burst de {who}"));
        }
    }
    // Always include anti-heal option when facing bruisers/enchanters or general team utility.
    if ap_user {
        push_hint(3165, "Corta-curas (Morello) vs curaciones rivales".to_string());
    } else {
        push_hint(3033, "Corta-curas (Recordatorio Mortal) vs curaciones rivales".to_string());
    }

    // Also include empirical situational items from KR/EUW high-Elo games for this champion.
    for &iid in base_situational {
        push_hint(iid, "Alternativa frecuente en KR/EUW Master+".to_string());
    }

    hints.truncate(6);
    hints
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
                wins: entry.get("wins").and_then(|v| v.as_i64()),
            })
        })
        .collect()
}

fn parse_id_variants(raw: &str, key: &str) -> Vec<IdListVariant> {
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
                Some(IdListVariant {
                    ids,
                    games: entry.get("games").and_then(|v| v.as_i64()).unwrap_or(0),
                    wins: entry.get("wins").and_then(|v| v.as_i64()),
                })
            }
        })
        .collect()
}

/// Computes Empirical-Bayes smoothed winrate delta (WPA) in percentage points
/// relative to the champion's baseline winrate. Returns `(winrate, 0.0)` if `wins` is unavailable.
fn empirical_wpa(baseline_wr: f64, games: i64, wins: Option<i64>) -> (f64, f64) {
    let Some(w) = wins else {
        return ((baseline_wr * 10.0).round() / 10.0, 0.0);
    };
    if games <= 0 {
        return ((baseline_wr * 10.0).round() / 10.0, 0.0);
    }
    const PRIOR_GAMES: f64 = 12.0;
    let prior_rate = (baseline_wr / 100.0).clamp(0.05, 0.95);
    let smoothed = ((w.clamp(0, games) as f64) + PRIOR_GAMES * prior_rate) / ((games as f64) + PRIOR_GAMES);
    let wr_pct = ((smoothed * 100.0) * 10.0).round() / 10.0;
    let delta = ((wr_pct - baseline_wr) * 10.0).round() / 10.0;
    (wr_pct, delta)
}

const MIN_COMPLETED_ITEM_GOLD: i64 = 900;

fn load_item_gold_map(conn: &Connection) -> std::collections::HashMap<i64, i64> {
    let mut map = std::collections::HashMap::new();
    let Ok(mut stmt) = conn.prepare("SELECT item_id, total_gold FROM items") else {
        return map;
    };
    if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))) {
        for (id, gold) in rows.flatten() {
            map.insert(id, gold);
        }
    }
    map
}

fn filter_completed_items(
    ids: &[i64],
    item_gold: &std::collections::HashMap<i64, i64>,
) -> Vec<i64> {
    if item_gold.is_empty() {
        return ids.to_vec();
    }
    ids.iter()
        .copied()
        .filter(|id| item_gold.get(id).copied().unwrap_or(0) >= MIN_COMPLETED_ITEM_GOLD)
        .collect()
}

fn load_top_skill_order(
    conn: &Connection,
    patch: &str,
    region_group: &str,
    champ_id: i64,
    role: &str,
) -> Option<String> {
    conn.query_row(
        "SELECT skill_order FROM champion_skill_orders
         WHERE patch = ?1 AND region_group = ?2 AND champ_id = ?3 AND role = ?4
         ORDER BY games DESC, wins DESC LIMIT 1",
        params![patch, region_group, champ_id, role],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn build_options_from_row(
    conn: &Connection,
    patch: &str,
    role: &str,
    champ_id: i64,
    my_profile: Option<&ChampProfile>,
    enemy_team_ids: &[i64],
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
    let spell_list = parse_id_variants(spells_raw, "spells");
    let core_list = parse_id_variants(core_raw, "items");
    let sit_list = parse_id_variants(sit_raw, "items");

    let count = rune_list
        .len()
        .max(core_list.len())
        .max(spell_list.len())
        .clamp(0, 3);
    if count == 0 {
        return Vec::new();
    }

    let names = [
        ("Estándar Meta (KR/EUW)", "meta"),
        ("Mayor Impacto (WPA)", "wpa"),
        ("Adaptativa / Situacional", "matchup"),
    ];
    let starting = default_starting_items(role, my_profile);
    let potions = default_potions_optionals(role, my_profile);

    // Heuristic contextual rune note inspired by iTero's matchup-aware rune selection.
    let mut enemy_ap = 0usize;
    let mut enemy_ad = 0usize;
    let mut enemy_tank = 0usize;
    for &eid in enemy_team_ids {
        if let Some(ep) = load_champ_profile(conn, eid) {
            match ep.damage_hint.as_str() {
                "AP" => enemy_ap += 1,
                "AD" => enemy_ad += 1,
                _ => {}
            }
            if ep.defense_stat >= 7 || ep.tags.contains("Tank") {
                enemy_tank += 1;
            }
        }
    }
    let context_rune_note = if enemy_tank >= 2 {
        Some("Vs 2+ tanques: prioriza Cut Down / daño prolongado en la rama secundaria.".to_string())
    } else if enemy_ap >= 3 {
        Some("Vs comp AP: valora Segundo Aliento / Coraza Ósea + HP escalable.".to_string())
    } else if enemy_ad >= 3 {
        Some("Vs comp AD: prioriza supervivencia en línea (HP plana/escalable o Coraza Ósea).".to_string())
    } else {
        None
    };

    let baseline_wr = winrate;
    let item_gold = load_item_gold_map(conn);
    let skill_order = load_top_skill_order(conn, patch, "GLOBAL_HIGH", champ_id, role)
        .or_else(|| load_top_skill_order(conn, patch, "LA1", champ_id, role));

    // Pick up to 3 distinct slots: index 0 stays most popular (Meta);
    // for slot 1+, prefer the highest empirical-WPA remaining variant when `wins` exists.
    let mut selected_core_indices: Vec<usize> = Vec::with_capacity(count);
    if !core_list.is_empty() {
        selected_core_indices.push(0);
        let mut remaining: Vec<(usize, f64)> = (1..core_list.len())
            .map(|idx| {
                let v = &core_list[idx];
                let (_, delta) = empirical_wpa(baseline_wr, v.games, v.wins);
                (idx, delta)
            })
            .collect();
        remaining.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        for (idx, _) in remaining {
            if selected_core_indices.len() >= count {
                break;
            }
            selected_core_indices.push(idx);
        }
    }

    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let distinct_rune = rune_list.get(i);
        let runes = distinct_rune.or_else(|| rune_list.first()).cloned();
        let spells = spell_list
            .get(i)
            .or_else(|| spell_list.first())
            .map(|v| v.ids.clone())
            .unwrap_or_default();
        let distinct_core_variant = selected_core_indices
            .get(i)
            .and_then(|&idx| core_list.get(idx));
        let core_variant = distinct_core_variant.or_else(|| core_list.first());
        let core_items = core_variant.map(|v| v.ids.clone()).unwrap_or_default();
        let raw_sit = sit_list
            .get(i)
            .or_else(|| sit_list.first())
            .map(|v| v.ids.clone())
            .unwrap_or_default();

        // Filter out consumables, wards, starters, and cheap components (total_gold < 900)
        // so "Item Build" stays clean with completed boots/legendaries like iTero.
        let clean_core = filter_completed_items(&core_items, &item_gold);
        let clean_sit = filter_completed_items(&raw_sit, &item_gold);

        let mut full_item_build = Vec::new();
        for iid in clean_core.into_iter().chain(clean_sit.iter().copied()) {
            if !full_item_build.contains(&iid) && full_item_build.len() < 6 {
                full_item_build.push(iid);
            }
        }
        // Pull extra completed items from other empirical variants if this slot came up short.
        if full_item_build.len() < 4 && !item_gold.is_empty() {
            for v in core_list.iter().chain(sit_list.iter()) {
                for iid in filter_completed_items(&v.ids, &item_gold) {
                    if !full_item_build.contains(&iid) && full_item_build.len() < 6 {
                        full_item_build.push(iid);
                    }
                }
            }
        }
        if full_item_build.is_empty() {
            full_item_build = core_items.clone();
        }
        let sit_for_alt = if clean_sit.is_empty() { raw_sit.as_slice() } else { clean_sit.as_slice() };

        let alternate_items = build_counter_alternate_items(
            conn,
            my_profile,
            enemy_team_ids,
            sit_for_alt,
            &full_item_build,
        );

        // Prefer real empirical wins from this slot's DISTINCT core or rune variant
        // so display fallbacks never leak option #1's stats onto option #2/#3.
        let (opt_games, opt_wins) = if let Some(cv) = distinct_core_variant.filter(|v| v.wins.is_some()) {
            (cv.games.max(0), cv.wins)
        } else if let Some(r) = distinct_rune.filter(|r| r.wins.is_some()) {
            (r.games.max(0), r.wins)
        } else {
            let g = distinct_core_variant
                .map(|v| v.games)
                .filter(|&g| g > 0)
                .or_else(|| distinct_rune.map(|r| r.games).filter(|&g| g > 0))
                .unwrap_or(games);
            (g, None)
        };
        let (opt_wr, wpa_delta) = empirical_wpa(baseline_wr, opt_games, opt_wins);

        let (default_label, archetype) = if i == 1 && !(opt_wins.is_some() && wpa_delta > 0.0) {
            ("Variante alternativa", "flex")
        } else {
            names.get(i).copied().unwrap_or(("Alternativa", "flex"))
        };
        let label = if label_prefix.is_empty() {
            default_label.to_string()
        } else if i == 0 {
            label_prefix.to_string()
        } else {
            default_label.to_string()
        };

        out.push(BuildOption {
            option_index: i + 1,
            label,
            archetype: archetype.to_string(),
            source_scope: scope.to_string(),
            games: opt_games,
            winrate: opt_wr,
            wpa_delta,
            rune_note: if i == 0 { context_rune_note.clone() } else { None },
            runes,
            spells,
            starting_items: starting.clone(),
            core_items: full_item_build,
            alternate_items,
            potions_optionals: potions.clone(),
            situational_items: raw_sit,
            skill_order: skill_order.clone(),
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
        let Some(p) = load_champ_profile(conn, cid) else {
            continue;
        };
        match p.damage_hint.as_str() {
            "AP" => ap_count += 1,
            "AD" => ad_count += 1,
            _ => {}
        }
        if p.defense_stat >= 7 || p.tags.contains("Tank") {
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

    let my_profile = load_champ_profile(conn, champ_id);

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
        conn,
        patch,
        role,
        champ_id,
        my_profile.as_ref(),
        enemy_team_ids,
        if chosen_enemy > 0 { "Top vs Matchup" } else { "Más popular (KR/EUW)" },
        scope,
        row.4,
        winrate,
        &row.0,
        &row.1,
        &row.2,
        &row.3,
    );

    if chosen_enemy > 0 && options.len() < 3 {
        if let Some(gen) = query_row("GLOBAL_HIGH", 0) {
            let gen_wr = if gen.4 > 0 {
                ((gen.5 as f64 / gen.4 as f64) * 1000.0).round() / 10.0
            } else {
                50.0
            };
            let extra = build_options_from_row(
                conn,
                patch,
                role,
                champ_id,
                my_profile.as_ref(),
                enemy_team_ids,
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

    if options.len() < 3 && scope != "Regional (LA1)" {
        if let Some(la) = query_row("LA1", 0) {
            let la_wr = if la.4 > 0 {
                ((la.5 as f64 / la.4 as f64) * 1000.0).round() / 10.0
            } else {
                50.0
            };
            let extra = build_options_from_row(
                conn,
                patch,
                role,
                champ_id,
                my_profile.as_ref(),
                enemy_team_ids,
                "Variante LAN (LA1)",
                "Regional (LA1)",
                la.4,
                la_wr,
                &la.0,
                &la.1,
                &la.2,
                &la.3,
            );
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
            INSERT INTO champions VALUES (103,'Ahri','Ahri','','["Mage"]','AP',3,8,4,'');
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
        assert_eq!(rec.options[0].wpa_delta, 0.0); // legacy snapshot without per-variant wins
        assert!(rec.options[0].rune_note.as_deref().unwrap_or("").contains("tanques"));
        assert!(!rec.options[0].starting_items.is_empty());
        assert!(!rec.options[0].potions_optionals.is_empty());
        assert!(rec.options[0].alternate_items.iter().any(|a| a.item_id == 3102 || a.item_id == 3135));
        assert!(rec.situational_notes.iter().any(|n| n.contains("AP")));
        assert!(rec.situational_notes.iter().any(|n| n.contains("tanques")));
    }

    #[test]
    fn empirical_wpa_ranks_highest_smoothed_variant_second() {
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
            INSERT INTO champions VALUES (145,'Kaisa','Kai''Sa','','["Marksman"]','HYBRID',8,5,3,'');
            INSERT INTO recommended_builds VALUES (
                '16.24','GLOBAL_HIGH',145,'BOTTOM',0,
                '[{"runes":{"primary_style":8000,"secondary_style":8200,"primary_perks":[8008,8009,9104,8014],"secondary_perks":[8226,8236],"stat_perks":[5005,5008,5001]},"games":60,"wins":30}]',
                '[{"spells":[4,7],"games":60,"wins":30}]',
                '[{"items":[3087,3124,3115],"games":40,"wins":20},{"items":[3031,3085,3036],"games":20,"wins":6},{"items":[3094,3124,4645],"games":20,"wins":16}]',
                '[{"items":[3157],"games":10,"wins":6}]',
                80,40
            );
            "#,
        )
        .expect("seed");

        let rec = recommend_build(&conn, "16.24", 145, "BOTTOM", None, &[], 15).expect("build");
        assert_eq!(rec.options.len(), 3);
        assert_eq!(rec.options[0].core_items[0], 3087); // Meta (most games)
        assert_eq!(rec.options[1].core_items[0], 3094); // Highest WPA (16/20 > 6/20)
        assert!(rec.options[1].wpa_delta > 0.0);
        assert_eq!(rec.options[2].core_items[0], 3031);
        assert!(rec.options[2].wpa_delta < 0.0);
    }

    #[test]
    fn asymmetric_rune_variants_do_not_inherit_option_one_core_stats() {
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
            INSERT INTO champions VALUES (103,'Ahri','Ahri','','["Mage"]','AP',3,8,4,'');
            INSERT INTO recommended_builds VALUES (
                '16.24','GLOBAL_HIGH',103,'MIDDLE',0,
                '[{"runes":{"primary_style":8100,"secondary_style":8200,"primary_perks":[8112,8126,8138,8106],"secondary_perks":[8226,8237],"stat_perks":[5008,5008,5001]},"games":30,"wins":18},{"runes":{"primary_style":8200,"secondary_style":8300,"primary_perks":[8229,8226,8210,8237],"secondary_perks":[8347,8304],"stat_perks":[5008,5008,5001]},"games":20,"wins":6}]',
                '[{"spells":[4,14],"games":50,"wins":25}]',
                '[{"items":[6655,3020,3089],"games":50,"wins":35}]',
                '[]',
                50,25
            );
            "#,
        )
        .expect("seed");

        let rec = recommend_build(&conn, "16.24", 103, "MIDDLE", None, &[], 15).expect("build");
        assert_eq!(rec.options.len(), 2);
        // Option #1 uses core_list[0] (35/50 -> positive WPA).
        assert!(rec.options[0].wpa_delta > 0.0);
        // Option #2 has no distinct core variant, so it uses rune_list[1] (6/20 -> negative WPA)
        // and uses the neutral label rather than "Mayor Impacto (WPA)".
        assert!(rec.options[1].wpa_delta < 0.0);
        assert_eq!(rec.options[1].archetype, "flex");
    }

    #[test]
    fn filters_wards_starters_and_components_from_item_build_block() {
        let conn = Connection::open_in_memory().expect("open");
        conn.execute_batch(
            r#"
            CREATE TABLE champions (
                champ_id INTEGER PRIMARY KEY, key_name TEXT, name TEXT, title TEXT,
                tags_json TEXT, damage_hint TEXT, attack_stat INTEGER, magic_stat INTEGER,
                defense_stat INTEGER, icon_url TEXT
            );
            CREATE TABLE items (
                item_id INTEGER PRIMARY KEY, name TEXT, total_gold INTEGER,
                tags_json TEXT, stats_json TEXT, purchasable INTEGER
            );
            CREATE TABLE recommended_builds (
                patch TEXT, region_group TEXT, champ_id INTEGER, role TEXT, enemy_champ_id INTEGER,
                rune_pages_json TEXT, spells_json TEXT, core_items_json TEXT,
                situational_items_json TEXT, games INTEGER, wins INTEGER
            );
            INSERT INTO champions VALUES (64,'LeeSin','Lee Sin','','["Fighter"]','AD',8,2,6,'');
            INSERT INTO items VALUES (2055,'Control Ward',75,'[]','{}',1);
            INSERT INTO items VALUES (1055,'Doran''s Blade',450,'[]','{}',1);
            INSERT INTO items VALUES (6692,'Eclipse',2900,'[]','{}',1);
            INSERT INTO items VALUES (3071,'Black Cleaver',3000,'[]','{}',1);
            INSERT INTO items VALUES (3047,'Plated Steelcaps',1200,'[]','{}',1);
            INSERT INTO items VALUES (3053,'Sterak''s Gage',3200,'[]','{}',1);
            INSERT INTO recommended_builds VALUES (
                '16.24','GLOBAL_HIGH',64,'JUNGLE',0,
                '[{"runes":{"primary_style":8000,"secondary_style":8300,"primary_perks":[8010,9111,9104,8017],"secondary_perks":[8304,8347],"stat_perks":[5005,5008,5011]},"games":24,"wins":12}]',
                '[{"spells":[4,11],"games":24,"wins":12}]',
                '[{"items":[2055,1055,6692],"games":20,"wins":10}]',
                '[{"items":[3071,3047,3053],"games":10,"wins":6}]',
                24,12
            );
            "#,
        )
        .expect("seed");

        let rec = recommend_build(&conn, "16.24", 64, "JUNGLE", None, &[], 15).expect("build");
        assert!(!rec.options[0].core_items.contains(&2055));
        assert!(!rec.options[0].core_items.contains(&1055));
        assert_eq!(rec.options[0].core_items, vec![6692, 3071, 3047, 3053]);
    }
}
