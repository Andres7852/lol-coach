import { useState } from "react";
import { RefreshCw, ChevronDown, Sparkles } from "lucide-react";
import type {
  ActiveAccountState,
  MasteryRecord,
  StoredMatchSummary,
  SummonerProfile,
  SyncProgressEvent,
} from "../lib/types";
import { formatDuration, formatQueue, parseMatchSummary } from "../lib/format";
import { analyzeCachedMatch, askGeminiCoach, type PostGameReport } from "../lib/tauri";

interface HomeViewProps {
  accountState: ActiveAccountState;
  profile: SummonerProfile | null;
  masteries: MasteryRecord[];
  matches: StoredMatchSummary[];
  hasRiotKey: boolean;
  syncing: boolean;
  syncProgress: SyncProgressEvent | null;
  onSync: () => Promise<void>;
  onLoadMore: () => Promise<void>;
  onOpenOnboarding: () => void;
}

export function HomeView({
  accountState,
  profile,
  masteries,
  matches,
  hasRiotKey,
  syncing,
  syncProgress,
  onSync,
  onLoadMore,
  onOpenOnboarding,
}: HomeViewProps) {
  const [report, setReport] = useState<PostGameReport | null>(null);
  const [aiCoaching, setAiCoaching] = useState<string | null>(null);
  const [benchmarkMode, setBenchmarkMode] = useState<"local" | "global">("local");
  const [analyzingId, setAnalyzingId] = useState<string | null>(null);
  const [reportError, setReportError] = useState<string | null>(null);

  async function handleAnalyze(matchId: string) {
    setAnalyzingId(matchId);
    setReportError(null);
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
      setReportError(String(err));
    } finally {
      setAnalyzingId(null);
    }
  }

  async function handleAiCoaching() {
    if (!report) return;
    setAnalyzingId(report.match_id);
    setReportError(null);
    try {
      const text = await askGeminiCoach("postgame", report, report.match_id);
      setAiCoaching(text);
    } catch (err) {
      setReportError(String(err));
    } finally {
      setAnalyzingId(null);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      <div className="panel-header" style={{ marginBottom: 0 }}>
        <div>
          <h1>Resumen de cuenta</h1>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            {accountState.state === "Unlinked"
              ? "Vincula tu cliente de LoL o Riot ID para sincronizar tu Elo, maestría e historial."
              : "Historial local cacheado en SQLite — las partidas terminadas no se vuelven a consultar a Riot."}
          </p>
        </div>
        <div style={{ display: "flex", gap: 10 }}>
          {accountState.state === "Unlinked" || !hasRiotKey ? (
            <button type="button" className="btn btn-primary" onClick={onOpenOnboarding}>
              Configurar cuenta
            </button>
          ) : (
            <button type="button" className="btn btn-primary" onClick={onSync} disabled={syncing}>
              <RefreshCw size={15} />
              {syncing ? "Sincronizando..." : "Sincronizar partidas"}
            </button>
          )}
        </div>
      </div>

      {syncing && syncProgress && (
        <div className="panel" style={{ padding: "12px 16px" }}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
            <span>Sincronizando {syncProgress.match_id}</span>
            <span className="mono">
              {syncProgress.current}/{syncProgress.total}
            </span>
          </div>
          <div className="progress-track">
            <div
              className="progress-fill"
              style={{
                width: `${syncProgress.total > 0 ? (syncProgress.current / syncProgress.total) * 100 : 0}%`,
              }}
            />
          </div>
        </div>
      )}

      <div className="stat-strip">
        <div className="stat-block">
          <div className="stat-label">Solo / Duo</div>
          <div className="stat-value mono">{profile?.solo_rank ?? "Sin rango"}</div>
          <div className="stat-sub mono">
            {profile?.solo_lp != null ? `${profile.solo_lp} LP` : "Sincroniza para actualizar"}
          </div>
        </div>
        <div className="stat-block">
          <div className="stat-label">Flex 5v5</div>
          <div className="stat-value mono">{profile?.flex_rank ?? "Sin rango"}</div>
          <div className="stat-sub mono">
            {profile?.flex_lp != null ? `${profile.flex_lp} LP` : "—"}
          </div>
        </div>
        <div className="stat-block">
          <div className="stat-label">Partidas cacheadas</div>
          <div className="stat-value mono">{matches.length}</div>
          <div className="stat-sub">
            {profile?.verified_source === "lcu"
              ? "Verificada por Cliente LoL"
              : profile
                ? "Vinculada por Riot ID"
                : "Sin datos aún"}
          </div>
        </div>
      </div>

      {reportError && (
        <div className="banner">
          <span>{reportError}</span>
        </div>
      )}

      {report && (
        <section className="panel">
          <div className="panel-header">
            <div>
              <h3>Análisis post-partida · {report.match_id}</h3>
              <span className="subtle mono" style={{ fontSize: 12 }}>
                {report.role} · CS/m {report.cs_per_min} · Visión/m {report.vision_per_min} · KP{" "}
                {Math.round(report.kp * 100)}% · Ganks pre-10m: {report.gank_deaths_pre10} ·
                Muertes alto coste: {report.high_cost_deaths}
              </span>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                className="btn"
                onClick={handleAiCoaching}
                disabled={analyzingId === report.match_id}
              >
                <Sparkles size={14} />
                Coach IA
              </button>
              <button type="button" className="btn" onClick={() => setReport(null)}>
                Cerrar
              </button>
            </div>
          </div>

          {aiCoaching && (
            <div className="panel" style={{ background: "var(--bg)", marginBottom: 14 }}>
              <p style={{ whiteSpace: "pre-line", margin: 0 }}>{aiCoaching}</p>
            </div>
          )}

          <div className="grid-2">
            <div>
              <h4 style={{ marginBottom: 6 }}>Fortalezas</h4>
              {report.strengths.length === 0 ? (
                <p className="muted">Sin datos de benchmark suficientes para este parche.</p>
              ) : (
                <ul style={{ margin: "0 0 0 18px", padding: 0 }}>
                  {report.strengths.map((s) => (
                    <li key={s}>{s}</li>
                  ))}
                </ul>
              )}
            </div>
            <div>
              <h4 style={{ marginBottom: 6 }}>Puntos prioritarios a mejorar</h4>
              {report.leaks.length === 0 ? (
                <p className="muted">Sin errores críticos detectados en los eventos.</p>
              ) : (
                <ul style={{ margin: "0 0 0 18px", padding: 0 }}>
                  {report.leaks.map((l) => (
                    <li key={l}>{l}</li>
                  ))}
                </ul>
              )}
            </div>
          </div>

          {report.events.length > 0 && (
            <div style={{ marginTop: 14 }}>
              <h4 style={{ marginBottom: 6 }}>Eventos clave con timestamp</h4>
              <table className="table-clean">
                <thead>
                  <tr>
                    <th>Fase</th>
                    <th>Minuto</th>
                    <th>Detalle</th>
                  </tr>
                </thead>
                <tbody>
                  {report.events.map((ev, i) => (
                    <tr key={`${ev.minute}-${i}`}>
                      <td className="mono">{ev.phase}</td>
                      <td className="mono">{ev.minute}</td>
                      <td>{ev.description}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </section>
      )}

      <div className="grid-2">
        <section className="panel">
          <div className="panel-header">
            <h3>Partidas recientes</h3>
            <select
              className="input"
              style={{ padding: "4px 8px", fontSize: 12 }}
              value={benchmarkMode}
              onChange={(e) => setBenchmarkMode(e.target.value as "local" | "global")}
              aria-label="Referencia de benchmark"
            >
              <option value="local">Benchmark: Mi Elo LAN</option>
              <option value="global">Benchmark: KR/EUW Master+</option>
            </select>
          </div>
          {matches.length === 0 ? (
            <p className="muted">No hay partidas en tu base local todavía.</p>
          ) : (
            <>
              <table className="table-clean">
                <thead>
                  <tr>
                    <th>Res.</th>
                    <th>Campeón</th>
                    <th>Cola</th>
                    <th>KDA</th>
                    <th>CS</th>
                    <th>Duración</th>
                    <th></th>
                  </tr>
                </thead>
                <tbody>
                  {matches.map((m) => {
                    const info = parseMatchSummary(m);
                    return (
                      <tr key={m.match_id}>
                        <td>
                          <span className={info?.win ? "win-tag" : "loss-tag"}>
                            {info?.win ? "WIN" : "LOSS"}
                          </span>
                        </td>
                        <td>
                          {info?.championName ?? `ID ${m.match_id}`}
                          {m.has_timeline && (
                            <span className="subtle mono" style={{ marginLeft: 6, fontSize: 10 }}>
                              TL
                            </span>
                          )}
                        </td>
                        <td className="muted">{formatQueue(m.queue_id)}</td>
                        <td className="mono">
                          {info ? `${info.kills}/${info.deaths}/${info.assists}` : "—"}
                        </td>
                        <td className="mono">{info?.cs ?? "—"}</td>
                        <td className="mono muted">{formatDuration(m.duration_sec)}</td>
                        <td>
                          <button
                            type="button"
                            className="btn"
                            style={{ padding: "4px 8px", fontSize: 12 }}
                            disabled={analyzingId === m.match_id}
                            onClick={() => handleAnalyze(m.match_id)}
                          >
                            {analyzingId === m.match_id ? "..." : "Analizar"}
                          </button>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              <div style={{ marginTop: 12, display: "flex", justifyContent: "center" }}>
                <button type="button" className="btn" onClick={onLoadMore} disabled={syncing}>
                  <ChevronDown size={15} />
                  Cargar más historial
                </button>
              </div>
            </>
          )}
        </section>

        <section className="panel">
          <div className="panel-header">
            <h3>Top maestría</h3>
            <span className="subtle mono" style={{ fontSize: 12 }}>
              {masteries.length} campeones
            </span>
          </div>
          {masteries.length === 0 ? (
            <p className="muted">Sincroniza tu cuenta para ver tus maestrías principales.</p>
          ) : (
            <table className="table-clean">
              <thead>
                <tr>
                  <th>Champ ID</th>
                  <th>Nivel</th>
                  <th>Puntos</th>
                </tr>
              </thead>
              <tbody>
                {masteries.map((row) => (
                  <tr key={row.champ_id}>
                    <td className="mono">#{row.champ_id}</td>
                    <td className="mono">M{row.mastery_level}</td>
                    <td className="mono">{row.mastery_points.toLocaleString("es-MX")}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      </div>
    </div>
  );
}
