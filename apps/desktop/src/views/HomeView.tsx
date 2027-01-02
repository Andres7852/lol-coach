import { useState } from "react";
import { RefreshCw, ChevronDown, Sparkles } from "lucide-react";
import type {
  ActiveAccountState,
  ChampionCatalogEntry,
  MasteryRecord,
  StoredMatchSummary,
  SummonerProfile,
  SyncProgressEvent,
} from "../lib/types";
import { formatDuration, formatQueue, parseMatchSummary } from "../lib/format";
import { analyzeCachedMatch, askGeminiCoach, type PostGameReport } from "../lib/tauri";
import {
  resolveChampion,
  SPOTLIGHT_CHAMPIONS,
  type ChampionIndex,
} from "../lib/champions";
import { ChampionAvatar } from "../components/ChampionAvatar";
import { AiCoachCard } from "../components/AiCoachCard";
import {
  buildShowcaseItems,
  ChampionShowcase3D,
} from "../components/ChampionShowcase3D";

interface HomeViewProps {
  accountState: ActiveAccountState;
  profile: SummonerProfile | null;
  masteries: MasteryRecord[];
  matches: StoredMatchSummary[];
  championIndex: ChampionIndex;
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
  championIndex,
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

  const resolveChamp = (id: number, keyOrName?: string): ChampionCatalogEntry | null =>
    resolveChampion(championIndex, id, keyOrName);

  const showcaseItems = buildShowcaseItems(
    masteries,
    (id) => resolveChamp(id),
    SPOTLIGHT_CHAMPIONS,
    profile?.solo_rank ? `${profile.solo_rank}${profile.solo_lp != null ? ` · ${profile.solo_lp} LP` : ""}` : undefined
  );

  const topPoints = masteries[0]?.mastery_points || 1;
  const needsSetup = accountState.state === "Unlinked" || !hasRiotKey;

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
      {/* Interactive 3D Rotating Champion Showcase Hero */}
      <ChampionShowcase3D
        items={showcaseItems}
        subtitle={
          masteries.length > 0
            ? "Tu vitrina de maestría · Vista 3D interactiva"
            : "Campeones destacados · Mueve el cursor sobre la carta"
        }
        actionLabel={
          needsSetup
            ? "Configurar cuenta"
            : syncing
              ? "Sincronizando..."
              : "Sincronizar partidas"
        }
        onActionClick={needsSetup ? onOpenOnboarding : onSync}
      />

      {syncing && syncProgress && (
        <div className="panel" style={{ padding: "12px 16px" }}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, marginBottom: 6 }}>
            <span style={{ display: "flex", alignItems: "center", gap: 6 }}>
              <RefreshCw size={13} /> Sincronizando {syncProgress.match_id}
            </span>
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
        <section className="panel view-enter">
          <div className="panel-header">
            <div className="champ-cell">
              <ChampionAvatar
                champion={resolveChamp(report.champ_id)}
                size={46}
                ring={report.win ? "live" : "danger"}
              />
              <div>
                <h3>Análisis post-partida · {report.match_id}</h3>
                <span className="subtle mono" style={{ fontSize: 12 }}>
                  {report.role} · CS/m {report.cs_per_min} · Visión/m {report.vision_per_min} · KP{" "}
                  {Math.round(report.kp * 100)}% · Ganks pre-10m: {report.gank_deaths_pre10} ·
                  Muertes alto coste: {report.high_cost_deaths}
                </span>
              </div>
            </div>
            <div style={{ display: "flex", gap: 8 }}>
              <button
                type="button"
                className="btn btn-primary"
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
            <div style={{ marginBottom: 14 }}>
              <AiCoachCard
                title={`Revisión Macro · ${report.match_id}`}
                subtitle="Gemini · Basado en tus timestamps y benchmarks"
                content={aiCoaching}
                onClose={() => setAiCoaching(null)}
              />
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
                    <th></th>
                  </tr>
                </thead>
                <tbody>
                  {matches.map((m) => {
                    const info = parseMatchSummary(m);
                    const ch = info ? resolveChamp(info.championId, info.championName) : null;
                    return (
                      <tr key={m.match_id}>
                        <td>
                          <span className={info?.win ? "win-tag" : "loss-tag"}>
                            {info?.win ? "WIN" : "LOSS"}
                          </span>
                        </td>
                        <td>
                          <div className="champ-cell">
                            <ChampionAvatar
                              champion={ch}
                              fallbackName={info?.championName}
                              size={32}
                              ring={info?.win ? "live" : "danger"}
                            />
                            <div>
                              <strong style={{ fontSize: 13 }}>
                                {ch?.name ?? info?.championName ?? `ID ${m.match_id}`}
                              </strong>
                              <div className="subtle mono" style={{ fontSize: 10 }}>
                                {formatDuration(m.duration_sec)}
                                {m.has_timeline ? " · TL" : ""}
                              </div>
                            </div>
                          </div>
                        </td>
                        <td className="muted">{formatQueue(m.queue_id)}</td>
                        <td className="mono">
                          {info ? `${info.kills}/${info.deaths}/${info.assists}` : "—"}
                        </td>
                        <td className="mono">{info?.cs ?? "—"}</td>
                        <td>
                          <button
                            type="button"
                            className="btn"
                            style={{ padding: "4px 9px", fontSize: 12 }}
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
            <p className="muted">Sincroniza tu cuenta para ver tus campeones e íconos principales.</p>
          ) : (
            <div className="mastery-grid">
              {masteries.slice(0, 8).map((row, idx) => {
                const ch = resolveChamp(row.champ_id);
                const pct = Math.max(8, Math.round((row.mastery_points / topPoints) * 100));
                return (
                  <div
                    key={row.champ_id}
                    className="mastery-card"
                    style={{ animationDelay: `${idx * 45}ms` }}
                  >
                    <ChampionAvatar
                      champion={ch}
                      fallbackName={`#${row.champ_id}`}
                      size={44}
                      ring={idx === 0 ? "accent" : "none"}
                    />
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ display: "flex", justifyContent: "space-between", gap: 6 }}>
                        <strong
                          style={{
                            fontSize: 13,
                            whiteSpace: "nowrap",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                          }}
                        >
                          {ch?.name ?? `#${row.champ_id}`}
                        </strong>
                        <span className="mono" style={{ fontSize: 11, color: "var(--accent)" }}>
                          M{row.mastery_level}
                        </span>
                      </div>
                      <div className="subtle mono" style={{ fontSize: 11 }}>
                        {row.mastery_points.toLocaleString("es-MX")} pts
                      </div>
                      <div className="mastery-bar-track">
                        <div className="mastery-bar-fill" style={{ width: `${pct}%` }} />
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
