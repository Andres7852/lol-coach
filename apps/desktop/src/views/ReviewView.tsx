import { useEffect, useMemo, useState } from "react";
import { BarChart3, Sparkles } from "lucide-react";
import type { StoredMatchSummary, SummonerProfile } from "../lib/types";
import {
  analyzeCachedMatch,
  askGeminiCoach,
  getProfileStats,
  type PostGameReport,
  type ProfileAggregateStats,
} from "../lib/tauri";
import { formatDuration, formatQueue, formatRole, parseMatchSummary } from "../lib/format";
import { resolveChampion, type ChampionIndex } from "../lib/champions";
import { ChampionAvatar } from "../components/ChampionAvatar";
import { AiCoachCard } from "../components/AiCoachCard";

interface ReviewViewProps {
  profile: SummonerProfile | null;
  matches: StoredMatchSummary[];
  championIndex: ChampionIndex;
}

export function ReviewView({ profile, matches, championIndex }: ReviewViewProps) {
  const [stats, setStats] = useState<ProfileAggregateStats | null>(null);
  const [resultFilter, setResultFilter] = useState<"all" | "win" | "loss">("all");
  const [benchmarkMode, setBenchmarkMode] = useState<"local" | "global">("local");
  const [report, setReport] = useState<PostGameReport | null>(null);
  const [aiCoaching, setAiCoaching] = useState<string | null>(null);
  const [loadingId, setLoadingId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void getProfileStats()
      .then(setStats)
      .catch(() => setStats(null));
  }, [matches.length]);

  const filteredMatches = useMemo(() => {
    return matches.filter((m) => {
      if (resultFilter === "all") return true;
      const p = parseMatchSummary(m);
      if (!p) return false;
      return resultFilter === "win" ? p.win : !p.win;
    });
  }, [matches, resultFilter]);

  async function handleAnalyze(matchId: string) {
    setLoadingId(matchId);
    setError(null);
    setAiCoaching(null);
    try {
      const tier = profile?.solo_rank?.split(" ")[0] ?? "GOLD";
      const data = await analyzeCachedMatch(
        matchId,
        benchmarkMode === "global" ? "GLOBAL_HIGH" : profile?.region ?? "LA1",
        benchmarkMode === "global" ? "MASTER+" : tier
      );
      setReport(data);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoadingId(null);
    }
  }

  async function handleAi() {
    if (!report) return;
    setLoadingId(report.match_id);
    setError(null);
    try {
      const text = await askGeminiCoach("postgame", report, report.match_id);
      setAiCoaching(text);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoadingId(null);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="panel-header" style={{ marginBottom: 0 }}>
        <div>
          <h1 style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <BarChart3 size={22} style={{ color: "var(--accent)" }} />
            Post-Partida y Estadísticas
          </h1>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            Rendimiento acumulado por rol y campeón, más revisión detallada con timestamps y benchmarks vs tu Elo o KR/EUW Master+.
          </p>
        </div>
        <select
          className="input"
          value={benchmarkMode}
          onChange={(e) => setBenchmarkMode(e.target.value as "local" | "global")}
        >
          <option value="local">Benchmark: Mi Elo ({profile?.region ?? "LA1"})</option>
          <option value="global">Benchmark: KR/EUW Master+</option>
        </select>
      </div>

      {stats && stats.total_games > 0 && (
        <>
          <div className="grid-3">
            <section className="panel">
              <span className="stat-label">Winrate reciente ({stats.total_games}p)</span>
              <div className="stat-value mono" style={{ color: stats.winrate >= 50 ? "var(--live)" : "var(--danger)" }}>
                {stats.winrate}%
              </div>
              <span className="subtle mono" style={{ fontSize: 12 }}>
                {stats.wins}V · {stats.losses}D · Racha{" "}
                {stats.current_streak > 0 ? `+${stats.current_streak}V` : `${stats.current_streak}D`}
              </span>
            </section>
            <section className="panel">
              <span className="stat-label">KDA Promedio</span>
              <div className="stat-value mono" style={{ color: "var(--accent)" }}>
                {stats.avg_kda}
              </div>
              <span className="subtle mono" style={{ fontSize: 12 }}>
                CS/m: {stats.avg_cs_per_min} · Vis/m: {stats.avg_vision_per_min}
              </span>
            </section>
            <section className="panel">
              <span className="stat-label">Rendimiento por rol</span>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginTop: 6 }}>
                {stats.by_role.slice(0, 4).map((r) => (
                  <span key={r.role} className="status-pill mono" style={{ fontSize: 11 }}>
                    {formatRole(r.role)} {r.winrate}% ({r.games})
                  </span>
                ))}
              </div>
            </section>
          </div>

          {stats.by_champion.length > 0 && (
            <section className="panel">
              <div className="panel-header">
                <h3>Estadísticas por campeón (caché local)</h3>
              </div>
              <table className="table-clean">
                <thead>
                  <tr>
                    <th>Campeón</th>
                    <th>Rol</th>
                    <th>Partidas</th>
                    <th>WR</th>
                    <th>K / D / A</th>
                    <th>CS/m</th>
                    <th>Vis/m</th>
                  </tr>
                </thead>
                <tbody>
                  {stats.by_champion.slice(0, 8).map((c) => (
                    <tr key={c.champ_id}>
                      <td>
                        <div className="champ-cell">
                          <ChampionAvatar champion={resolveChampion(championIndex, c.champ_id, c.champ_name)} size={28} />
                          <strong>{c.champ_name}</strong>
                        </div>
                      </td>
                      <td className="mono muted">{formatRole(c.role)}</td>
                      <td className="mono">{c.games}</td>
                      <td className="mono" style={{ color: c.winrate >= 50 ? "var(--live)" : "var(--danger)" }}>
                        {c.winrate}%
                      </td>
                      <td className="mono muted">
                        {c.avg_kills} / {c.avg_deaths} / {c.avg_assists}
                      </td>
                      <td className="mono">{c.avg_cs_per_min}</td>
                      <td className="mono">{c.avg_vision_per_min}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}
        </>
      )}

      {error && (
        <div className="banner" style={{ marginBottom: 0 }}>
          <span>{error}</span>
        </div>
      )}

      {report && (
        <section className="panel view-enter">
          <div className="panel-header">
            <div>
              <h3>Revisión · {report.match_id}</h3>
              <span className="mono subtle" style={{ fontSize: 12 }}>
                {formatRole(report.role)} · CS/m {report.cs_per_min} · Vis/m {report.vision_per_min} · KP{" "}
                {Math.round(report.kp * 100)}% · Ganks pre-10m: {report.gank_deaths_pre10} · Muertes alto coste:{" "}
                {report.high_cost_deaths}
              </span>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button type="button" className="btn btn-primary" onClick={() => void handleAi()} disabled={loadingId === report.match_id}>
                <Sparkles size={14} /> Coach IA
              </button>
              <button type="button" className="btn" onClick={() => setReport(null)}>
                Cerrar
              </button>
            </div>
          </div>

          <div className="grid-2" style={{ marginBottom: 12 }}>
            <div>
              <span className="stat-label">Fortalezas</span>
              <ul style={{ margin: "6px 0 0", paddingLeft: 18 }}>
                {report.strengths.length === 0 ? (
                  <li className="muted">Sin datos de benchmark suficientes para este parche.</li>
                ) : (
                  report.strengths.map((s) => <li key={s}>{s}</li>)
                )}
              </ul>
            </div>
            <div>
              <span className="stat-label">Prioridades a mejorar</span>
              <ul style={{ margin: "6px 0 0", paddingLeft: 18 }}>
                {report.leaks.length === 0 ? (
                  <li className="muted">Partida muy limpia según los umbrales.</li>
                ) : (
                  report.leaks.map((p) => <li key={p}>{p}</li>)
                )}
              </ul>
            </div>
          </div>

          {report.comparisons.length > 0 && (
            <table className="table-clean" style={{ marginBottom: 12 }}>
              <thead>
                <tr>
                  <th>Métrica</th>
                  <th>Tú</th>
                  <th>p25</th>
                  <th>p50 (Elo)</th>
                  <th>p75</th>
                  <th>Delta</th>
                </tr>
              </thead>
              <tbody>
                {report.comparisons.map((cmp) => (
                  <tr key={cmp.metric}>
                    <td className="mono">{cmp.metric}</td>
                    <td className="mono" style={{ fontWeight: 600 }}>{cmp.player_value}</td>
                    <td className="mono muted">{cmp.p25}</td>
                    <td className="mono muted">{cmp.p50}</td>
                    <td className="mono muted">{cmp.p75}</td>
                    <td className="mono" style={{ color: cmp.delta_vs_p50 >= 0 ? "var(--live)" : "var(--danger)" }}>
                      {cmp.delta_vs_p50 >= 0 ? `+${cmp.delta_vs_p50}` : cmp.delta_vs_p50}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          {report.events.length > 0 && (
            <table className="table-clean">
              <thead>
                <tr>
                  <th>Fase</th>
                  <th>Minuto</th>
                  <th>Evento</th>
                </tr>
              </thead>
              <tbody>
                {report.events.map((ev, idx) => (
                  <tr key={idx}>
                    <td className="mono muted">{ev.phase}</td>
                    <td className="mono">{ev.minute}</td>
                    <td>{ev.description}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}

          {aiCoaching && (
            <div style={{ marginTop: 14 }}>
              <AiCoachCard
                title={`Análisis Post-Partida · ${report.match_id}`}
                subtitle="Gemini · Errores prioritarios y objetivo medible"
                content={aiCoaching}
                onClose={() => setAiCoaching(null)}
              />
            </div>
          )}
        </section>
      )}

      <section className="panel">
        <div className="panel-header">
          <h3>Historial para revisar ({filteredMatches.length})</h3>
          <div style={{ display: "flex", gap: 6 }}>
            {(["all", "win", "loss"] as const).map((f) => (
              <button
                key={f}
                type="button"
                className={`btn ${resultFilter === f ? "btn-primary" : ""}`}
                style={{ padding: "5px 10px", fontSize: 12 }}
                onClick={() => setResultFilter(f)}
              >
                {f === "all" ? "Todas" : f === "win" ? "Victorias" : "Derrotas"}
              </button>
            ))}
          </div>
        </div>
        {filteredMatches.length === 0 ? (
          <p className="muted">Sin partidas cacheadas con este filtro.</p>
        ) : (
          <table className="table-clean">
            <thead>
              <tr>
                <th>Res.</th>
                <th>Campeón</th>
                <th>Cola</th>
                <th>KDA</th>
                <th>CS</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {filteredMatches.map((m) => {
                const p = parseMatchSummary(m);
                return (
                  <tr key={m.match_id}>
                    <td>
                      <span className={`status-pill mono ${p?.win ? "live" : ""}`} style={{ fontSize: 11, padding: "2px 8px", color: p?.win ? "var(--live)" : "var(--danger)" }}>
                        {p?.win ? "WIN" : "LOSS"}
                      </span>
                    </td>
                    <td>
                      <div className="champ-cell">
                        <ChampionAvatar champion={resolveChampion(championIndex, p?.championId ?? 0, p?.championName)} size={30} />
                        <div>
                          <strong>{p?.championName ?? "—"}</strong>
                          <div className="subtle mono" style={{ fontSize: 11 }}>
                            {formatDuration(m.duration_sec)} · {m.patch}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td className="muted">{formatQueue(m.queue_id)}</td>
                    <td className="mono">{p ? `${p.kills}/${p.deaths}/${p.assists}` : "—"}</td>
                    <td className="mono">{p?.cs ?? "—"}</td>
                    <td>
                      <button
                        type="button"
                        className="btn"
                        disabled={loadingId === m.match_id}
                        onClick={() => void handleAnalyze(m.match_id)}
                      >
                        {loadingId === m.match_id ? "Analizando..." : "Analizar"}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
