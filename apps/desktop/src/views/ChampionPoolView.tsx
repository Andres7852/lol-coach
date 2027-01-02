import { useCallback, useEffect, useState } from "react";
import { Layers, Sparkles, AlertTriangle, CheckCircle2 } from "lucide-react";
import {
  askGeminiCoach,
  getChampionPoolReport,
  type ChampionPoolReport,
} from "../lib/tauri";
import { formatRole } from "../lib/format";
import { resolveChampion, type ChampionIndex } from "../lib/champions";
import { ChampionAvatar } from "../components/ChampionAvatar";
import { AiCoachCard } from "../components/AiCoachCard";

interface ChampionPoolViewProps {
  championIndex: ChampionIndex;
}

const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"] as const;
const PLAYSTYLES = [
  { id: "equilibrado", label: "Equilibrado", desc: "Prioriza cubrir huecos del meta" },
  { id: "agresivo", label: "Agresivo / Carry", desc: "Asesinos y duelistas con snowball" },
  { id: "escalado", label: "Escalado / Late", desc: "Tiradores y magos de late game" },
  { id: "engage", label: "Engage / Frontline", desc: "Tanques e iniciadores de teamfight" },
  { id: "control", label: "Control / Utilidad", desc: "Magos de control y supports" },
] as const;

export function ChampionPoolView({ championIndex }: ChampionPoolViewProps) {
  const [role, setRole] = useState<string>("MIDDLE");
  const [playstyle, setPlaystyle] = useState<string>("equilibrado");
  const [report, setReport] = useState<ChampionPoolReport | null>(null);
  const [aiAdvice, setAiAdvice] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    setAiAdvice(null);
    try {
      const data = await getChampionPoolReport(role, playstyle);
      setReport(data);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, [role, playstyle]);

  useEffect(() => {
    void load();
  }, [load]);

  async function handleAskAi() {
    if (!report) return;
    setLoading(true);
    setError(null);
    try {
      const text = await askGeminiCoach("draft", {
        task: "champion_pool_builder",
        role: report.role,
        playstyle: report.playstyle,
        coverage: report.coverage,
        gaps: report.gaps,
        current_pool: report.current_pool.slice(0, 6),
        suggestions: report.suggestions.slice(0, 4),
      });
      setAiAdvice(text);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="panel-header" style={{ marginBottom: 0 }}>
        <div>
          <h1 style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Layers size={22} style={{ color: "var(--accent)" }} />
            Champion Pool Builder
          </h1>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            Replica el analizador de pool de iTero: detecta qué te falta (AP/AD/Frontline) y recomienda los 3–5 picks ideales según tu estilo.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <select className="input" value={role} onChange={(e) => setRole(e.target.value)}>
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {formatRole(r)}
              </option>
            ))}
          </select>
          {report && (
            <button type="button" className="btn btn-primary" onClick={() => void handleAskAi()} disabled={loading}>
              <Sparkles size={15} />
              Optimizar con IA
            </button>
          )}
        </div>
      </div>

      {/* Playstyle quick quiz */}
      <section className="panel">
        <div className="panel-header">
          <h3>Quiz rápido de estilo de juego</h3>
          <span className="subtle mono" style={{ fontSize: 12 }}>
            Ajusta las sugerencias a cómo te gusta jugar
          </span>
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(170px, 1fr))", gap: 8 }}>
          {PLAYSTYLES.map((st) => (
            <button
              key={st.id}
              type="button"
              className={`btn ${playstyle === st.id ? "btn-primary" : ""}`}
              style={{
                display: "flex",
                flexDirection: "column",
                alignItems: "flex-start",
                textAlign: "left",
                padding: "10px 12px",
                height: "auto",
                gap: 2,
              }}
              onClick={() => setPlaystyle(st.id)}
            >
              <strong style={{ fontSize: 13 }}>{st.label}</strong>
              <span style={{ fontSize: 11, opacity: 0.78 }}>{st.desc}</span>
            </button>
          ))}
        </div>
      </section>

      {error && (
        <div className="banner" style={{ marginBottom: 0 }}>
          <span>{error}</span>
        </div>
      )}

      {report && (
        <>
          <div className="grid-3">
            <section className="panel">
              <span className="stat-label">Balance de daño (Top 6)</span>
              <div className="stat-value mono" style={{ fontSize: 22 }}>
                AD {report.coverage.ad} · AP {report.coverage.ap} · HYB {report.coverage.hybrid}
              </div>
              <span className="subtle" style={{ fontSize: 12 }}>
                Total evaluado: {report.coverage.total} campeones
              </span>
            </section>
            <section className="panel">
              <span className="stat-label">Frontline / Aguante</span>
              <div className="stat-value mono" style={{ color: report.coverage.frontline > 0 ? "var(--live)" : "var(--danger)" }}>
                {report.coverage.frontline}
              </div>
              <span className="subtle" style={{ fontSize: 12 }}>
                Tanques o luchadores en tu pool
              </span>
            </section>
            <section className="panel">
              <span className="stat-label">Estado del pool</span>
              <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 6 }}>
                {report.gaps.length === 0 ? (
                  <span className="status-pill live" style={{ fontSize: 12 }}>
                    <CheckCircle2 size={13} /> Pool bien equilibrado
                  </span>
                ) : (
                  report.gaps.map((g) => (
                    <span key={g} className="status-pill warn" style={{ fontSize: 11, whiteSpace: "normal" }}>
                      <AlertTriangle size={12} /> {g}
                    </span>
                  ))
                )}
              </div>
            </section>
          </div>

          {aiAdvice && (
            <AiCoachCard
              title={`Estrategia de Champion Pool · ${formatRole(role)}`}
              subtitle="Gemini · Huecos de daño, frontline y estilo"
              content={aiAdvice}
              onClose={() => setAiAdvice(null)}
            />
          )}

          <div className="grid-2">
            <section className="panel">
              <div className="panel-header">
                <h3>Tu pool detectado ({formatRole(role)})</h3>
                <span className="subtle mono" style={{ fontSize: 12 }}>
                  {report.current_pool.length} champs
                </span>
              </div>
              {report.current_pool.length === 0 ? (
                <p className="muted">
                  Sincroniza tus partidas en Resumen para detectar automáticamente tus campeones más jugados en este rol.
                </p>
              ) : (
                <table className="table-clean">
                  <thead>
                    <tr>
                      <th>Campeón</th>
                      <th>Maestría</th>
                      <th>Tuyo</th>
                      <th>Meta</th>
                      <th>Veredicto</th>
                    </tr>
                  </thead>
                  <tbody>
                    {report.current_pool.map((c) => (
                      <tr key={c.champ_id}>
                        <td>
                          <div className="champ-cell">
                            <ChampionAvatar champion={resolveChampion(championIndex, c.champ_id, c.name)} size={30} />
                            <div>
                              <strong>{c.name}</strong>
                              <div className="subtle mono" style={{ fontSize: 10 }}>{c.damage_hint}</div>
                            </div>
                          </div>
                        </td>
                        <td className="mono muted">M{c.mastery_level}</td>
                        <td className="mono">
                          {c.personal_games > 0 ? `${c.personal_wr}% (${c.personal_games}p)` : "—"}
                        </td>
                        <td className="mono muted">{c.meta_games > 0 ? `${c.meta_wr}%` : "—"}</td>
                        <td>
                          <span
                            className={`status-pill mono ${c.verdict === "Mantener" ? "live" : c.verdict === "Revisar" ? "warn" : ""}`}
                            style={{ fontSize: 11, padding: "2px 8px" }}
                            title={c.reason}
                          >
                            {c.verdict}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
            </section>

            <section className="panel">
              <div className="panel-header">
                <h3>Sugerencias para añadir</h3>
                <span className="subtle mono" style={{ fontSize: 12 }}>
                  Cubre tus huecos + estilo
                </span>
              </div>
              {report.suggestions.length === 0 ? (
                <p className="muted">Sin sugerencias disponibles (descarga el snapshot en Ajustes).</p>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                  {report.suggestions.map((s) => (
                    <div
                      key={s.champ_id}
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        padding: "10px 12px",
                        borderRadius: "var(--radius-md)",
                        border: "1px solid var(--border)",
                        background: "var(--bg)",
                        gap: 10,
                      }}
                    >
                      <div className="champ-cell">
                        <ChampionAvatar champion={resolveChampion(championIndex, s.champ_id, s.name)} size={36} ring="accent" />
                        <div>
                          <strong>{s.name}</strong>
                          <div className="subtle" style={{ fontSize: 12 }}>{s.reason}</div>
                        </div>
                      </div>
                      <div style={{ textAlign: "right" }}>
                        <div className="mono" style={{ color: "var(--accent)", fontWeight: 700 }}>
                          {s.fit_score}
                        </div>
                        <div className="mono subtle" style={{ fontSize: 11 }}>
                          {s.meta_wr}% WR · {s.meta_games}p
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>
          </div>
        </>
      )}
    </div>
  );
}
