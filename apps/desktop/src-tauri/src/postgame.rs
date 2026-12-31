use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimestampedIssue {
    pub phase: String,
    pub minute: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkComparison {
    pub metric: String,
    pub player_value: f64,
    pub p25: f64,
    pub p50: f64,
    pub p75: f64,
    pub delta_vs_p50: f64,
    pub benchmark_scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PostGameReport {
    pub match_id: String,
    pub champ_id: i64,
    pub role: String,
    pub win: bool,
    pub has_timeline: bool,
    pub cs10: Option<f64>,
    pub cs_per_min: f64,
    pub gd10: Option<f64>,
    pub gd14: Option<f64>,
    pub deaths_pre10: i64,
    pub gank_deaths_pre10: i64,
    pub high_cost_deaths: i64,
    pub obj_participations: i64,
    pub kp: f64,
    pub vision_per_min: f64,
    pub dmg_share: f64,
    pub control_wards: i64,
    pub comparisons: Vec<BenchmarkComparison>,
    pub strengths: Vec<String>,
    pub leaks: Vec<String>,
    pub events: Vec<TimestampedIssue>,
}

fn fmt_ts(ms: i64) -> String {
    let total_sec = (ms / 1000).max(0);
    format!("{}:{:02}", total_sec / 60, total_sec % 60)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn lookup_benchmark(
    snap: &Connection,
    patch: &str,
    region_group: &str,
    elo_tier: &str,
    role: &str,
    champ_id: i64,
    metric: &str,
) -> Option<(f64, f64, f64, String)> {
    let query = |cid: i64, label: &str| -> Option<(f64, f64, f64, String)> {
        snap.query_row(
            "SELECT p25, p50, p75, samples FROM role_benchmarks
             WHERE patch = ?1 AND region_group = ?2 AND elo_tier = ?3
               AND role = ?4 AND champ_id = ?5 AND metric = ?6",
            params![patch, region_group, elo_tier, role, cid, metric],
            |r| {
                let samples: i64 = r.get(3)?;
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, format!("{label} (n={samples})")))
            },
        )
        .optional()
        .ok()
        .flatten()
    };

    query(champ_id, &format!("{region_group} {elo_tier} {role}"))
        .or_else(|| query(0, &format!("{region_group} {elo_tier} {role}")))
}

pub fn analyze_match(
    match_json: &serde_json::Value,
    timeline_json: Option<&serde_json::Value>,
    target_puuid: &str,
    snapshot_conn: Option<&Connection>,
    benchmark_region_group: &str,
    benchmark_elo_tier: &str,
) -> Option<PostGameReport> {
    let match_id = match_json
        .get("metadata")
        .and_then(|m| m.get("matchId"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let info = match_json.get("info")?;
    let duration_sec = info.get("gameDuration").and_then(|v| v.as_i64()).unwrap_or(0);
    let minutes = (duration_sec as f64 / 60.0).max(1.0);
    let patch: String = info
        .get("gameVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .split('.')
        .take(2)
        .collect::<Vec<_>>()
        .join(".");

    let parts = info.get("participants")?.as_array()?;
    let mut team_dmg: HashMap<i64, i64> = HashMap::new();
    let mut role_to_pid: HashMap<(i64, String), i64> = HashMap::new();
    let mut target = None;

    for p in parts {
        let tid = p.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0);
        let pid = p.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
        let role = p
            .get("teamPosition")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_ascii_uppercase();
        *team_dmg.entry(tid).or_insert(0) += p
            .get("totalDamageDealtToChampions")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        if !role.is_empty() {
            role_to_pid.insert((tid, role), pid);
        }
        if p.get("puuid").and_then(|v| v.as_str()) == Some(target_puuid) {
            target = Some(p);
        }
    }

    let me = target?;
    let my_pid = me.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
    let my_team = me.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0);
    let enemy_team = if my_team == 100 { 200 } else { 100 };
    let champ_id = me.get("championId").and_then(|v| v.as_i64()).unwrap_or(0);
    let role = me
        .get("teamPosition")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_uppercase();
    let win = me.get("win").and_then(|v| v.as_bool()).unwrap_or(false);
    let cs_total = me.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
        + me.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0);
    let cs_per_min = round2(cs_total as f64 / minutes);
    let vision_per_min = round2(
        me.get("visionScore").and_then(|v| v.as_i64()).unwrap_or(0) as f64 / minutes,
    );
    let kp = round2(
        me.get("challenges")
            .and_then(|c| c.get("killParticipation"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0),
    );
    let my_dmg = me
        .get("totalDamageDealtToChampions")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let total_t_dmg = team_dmg.get(&my_team).copied().unwrap_or(1).max(1);
    let dmg_share = round2(my_dmg as f64 / total_t_dmg as f64);
    let control_wards = me
        .get("visionWardsBoughtInGame")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let opp_pid = role_to_pid.get(&(enemy_team, role.clone())).copied();
    let mut lane_opps: HashSet<i64> = HashSet::new();
    if role == "BOTTOM" || role == "UTILITY" {
        for r in ["BOTTOM", "UTILITY"] {
            if let Some(&pid) = role_to_pid.get(&(enemy_team, r.to_string())) {
                lane_opps.insert(pid);
            }
        }
    } else if let Some(oid) = opp_pid {
        lane_opps.insert(oid);
    }

    let mut has_timeline = false;
    let mut cs10 = None;
    let mut gd10 = None;
    let mut gd14 = None;
    let mut deaths_pre10 = 0i64;
    let mut gank_deaths_pre10 = 0i64;
    let mut high_cost_deaths = 0i64;
    let mut obj_participations = 0i64;
    let mut events = Vec::new();

    if let Some(frames) = timeline_json
        .and_then(|t| t.get("info"))
        .and_then(|i| i.get("frames"))
        .and_then(|f| f.as_array())
    {
        if !frames.is_empty() {
            has_timeline = true;
            let pid_key = my_pid.to_string();
            let opp_key = opp_pid.map(|o| o.to_string());

            if let Some(pf10) = frames.get(10).and_then(|f| f.get("participantFrames")).and_then(|m| m.get(&pid_key)) {
                cs10 = Some(
                    (pf10.get("minionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
                        + pf10.get("jungleMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0))
                        as f64,
                );
                if let Some(ref ok) = opp_key {
                    if let Some(op10) = frames[10].get("participantFrames").and_then(|m| m.get(ok)) {
                        gd10 = Some(
                            (pf10.get("totalGold").and_then(|v| v.as_i64()).unwrap_or(0)
                                - op10.get("totalGold").and_then(|v| v.as_i64()).unwrap_or(0))
                                as f64,
                        );
                    }
                }
            }

            if let Some(pf14) = frames.get(14).and_then(|f| f.get("participantFrames")).and_then(|m| m.get(&pid_key)) {
                if let Some(ref ok) = opp_key {
                    if let Some(op14) = frames[14].get("participantFrames").and_then(|m| m.get(ok)) {
                        gd14 = Some(
                            (pf14.get("totalGold").and_then(|v| v.as_i64()).unwrap_or(0)
                                - op14.get("totalGold").and_then(|v| v.as_i64()).unwrap_or(0))
                                as f64,
                        );
                    }
                }
            }

            // First gather major objective timestamps for high-cost death correlation (60s window).
            let mut objective_ts: Vec<i64> = Vec::new();
            for frame in frames {
                for ev in frame.get("events").and_then(|v| v.as_array()).into_iter().flatten() {
                    if ev.get("type").and_then(|v| v.as_str()) == Some("ELITE_MONSTER_KILL") {
                        let mtype = ev.get("monsterType").and_then(|v| v.as_str()).unwrap_or("");
                        if matches!(mtype, "DRAGON" | "BARON_NASHOR" | "RIFTHERALD" | "HORDE" | "ATAKHAN") {
                            let ts = ev.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
                            objective_ts.push(ts);
                            let killer = ev.get("killerId").and_then(|v| v.as_i64()).unwrap_or(0);
                            let assisted = ev
                                .get("assistingParticipantIds")
                                .and_then(|v| v.as_array())
                                .map(|a| a.iter().filter_map(|x| x.as_i64()).any(|id| id == my_pid))
                                .unwrap_or(false);
                            if killer == my_pid || assisted {
                                obj_participations += 1;
                            }
                        }
                    }
                }
            }

            for frame in frames {
                for ev in frame.get("events").and_then(|v| v.as_array()).into_iter().flatten() {
                    if ev.get("type").and_then(|v| v.as_str()) != Some("CHAMPION_KILL") {
                        continue;
                    }
                    let victim = ev.get("victimId").and_then(|v| v.as_i64()).unwrap_or(0);
                    if victim != my_pid {
                        continue;
                    }
                    let ts = ev.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0);
                    let phase = if ts < 840_000 {
                        "Early"
                    } else if ts < 1_500_000 {
                        "Mid"
                    } else {
                        "Late"
                    };

                    if ts < 600_000 {
                        deaths_pre10 += 1;
                        let killer = ev.get("killerId").and_then(|v| v.as_i64()).unwrap_or(0);
                        let mut attackers = vec![killer];
                        if let Some(arr) = ev.get("assistingParticipantIds").and_then(|v| v.as_array()) {
                            attackers.extend(arr.iter().filter_map(|x| x.as_i64()));
                        }
                        if attackers.iter().any(|&a| a > 0 && !lane_opps.contains(&a)) {
                            gank_deaths_pre10 += 1;
                            events.push(TimestampedIssue {
                                phase: phase.into(),
                                minute: fmt_ts(ts),
                                description: "Muerte por gank/roam temprano antes del minuto 10.".into(),
                            });
                        }
                    }

                    if objective_ts.iter().any(|&ots| ots >= ts && ots - ts <= 60_000) {
                        high_cost_deaths += 1;
                        events.push(TimestampedIssue {
                            phase: phase.into(),
                            minute: fmt_ts(ts),
                            description: "Muerte de alto coste dentro de los 60s previos a un objetivo mayor.".into(),
                        });
                    }
                }
            }
        }
    }

    let mut comparisons = Vec::new();
    let mut strengths = Vec::new();
    let mut leaks = Vec::new();

    if let Some(snap) = snapshot_conn {
        let metrics: Vec<(&str, f64, bool)> = vec![
            ("cs_per_min", cs_per_min, true),
            ("vision_per_min", vision_per_min, true),
            ("kp", kp, true),
            ("dmg_share", dmg_share, true),
            ("deaths_pre10", deaths_pre10 as f64, false),
            ("gank_deaths_pre10", gank_deaths_pre10 as f64, false),
        ];
        for (metric, val, higher_is_better) in metrics {
            if let Some((p25, p50, p75, scope)) = lookup_benchmark(
                snap,
                &patch,
                benchmark_region_group,
                benchmark_elo_tier,
                &role,
                champ_id,
                metric,
            ) {
                let delta = round2(val - p50);
                comparisons.push(BenchmarkComparison {
                    metric: metric.to_string(),
                    player_value: val,
                    p25,
                    p50,
                    p75,
                    delta_vs_p50: delta,
                    benchmark_scope: scope,
                });
                let good = if higher_is_better { val >= p75 } else { val <= p25 };
                let bad = if higher_is_better { val <= p25 } else { val >= p75 };
                if good && strengths.len() < 3 {
                    strengths.push(format!("{metric}: {val} (mediana {p50})"));
                } else if bad && leaks.len() < 3 {
                    leaks.push(format!("{metric}: {val} (mediana {p50})"));
                }
            }
        }
    }

    if gank_deaths_pre10 > 0 && leaks.len() < 3 {
        leaks.push(format!("{gank_deaths_pre10} muerte(s) a gank antes del min 10."));
    }
    if high_cost_deaths > 0 && leaks.len() < 3 {
        leaks.push(format!("{high_cost_deaths} muerte(s) de alto coste antes de objetivo mayor."));
    }

    Some(PostGameReport {
        match_id,
        champ_id,
        role,
        win,
        has_timeline,
        cs10,
        cs_per_min,
        gd10,
        gd14,
        deaths_pre10,
        gank_deaths_pre10,
        high_cost_deaths,
        obj_participations,
        kp,
        vision_per_min,
        dmg_share,
        control_wards,
        comparisons,
        strengths,
        leaks,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_gank_and_high_cost_objective_deaths_with_timestamps() {
        let match_json = serde_json::json!({
            "metadata": {"matchId": "LA1_500"},
            "info": {
                "gameVersion": "16.1.1",
                "gameDuration": 1800,
                "participants": [
                    {
                        "participantId": 3, "teamId": 100, "puuid": "me", "championId": 103,
                        "teamPosition": "MIDDLE", "win": false, "totalMinionsKilled": 170,
                        "neutralMinionsKilled": 0, "visionScore": 24, "visionWardsBoughtInGame": 2,
                        "totalDamageDealtToChampions": 20000,
                        "challenges": {"killParticipation": 0.45}
                    },
                    {
                        "participantId": 8, "teamId": 200, "puuid": "opp", "championId": 61,
                        "teamPosition": "MIDDLE", "win": true, "totalDamageDealtToChampions": 22000
                    },
                    {
                        "participantId": 7, "teamId": 200, "puuid": "jg", "championId": 113,
                        "teamPosition": "JUNGLE", "win": true, "totalDamageDealtToChampions": 14000
                    }
                ]
            }
        });
        let tl_json = serde_json::json!({
            "info": {
                "frames": [
                    {"events": []}, {"events": []}, {"events": []}, {"events": []}, {"events": []},
                    {"events": []},
                    {"events": [
                        {"type": "CHAMPION_KILL", "timestamp": 360_000, "victimId": 3, "killerId": 8, "assistingParticipantIds": [7]}
                    ]},
                    {"events": [
                        {"type": "ELITE_MONSTER_KILL", "timestamp": 400_000, "killerId": 7, "assistingParticipantIds": [8], "monsterType": "DRAGON"}
                    ]}
                ]
            }
        });
        let report = analyze_match(&match_json, Some(&tl_json), "me", None, "LA1", "GOLD")
            .expect("report");
        assert!(report.has_timeline);
        assert_eq!(report.deaths_pre10, 1);
        assert_eq!(report.gank_deaths_pre10, 1);
        assert_eq!(report.high_cost_deaths, 1);
        assert_eq!(report.events.len(), 2);
        assert_eq!(report.events[0].minute, "6:00");
    }
}
