import { useState } from "react";
import { RefreshCw, Sparkles } from "lucide-react";
import type { ChampionCatalogEntry, SanitizedChampSelect } from "../lib/types";
import {
  askGeminiCoach,
  getDraftRecommendations,
  getDynamicBuild,
  getLiveChampSelect,
  getPremadeTeamPlans,
  importLolCoachRunes,
  type DraftCandidate,
  type DynamicBuildRecommendation,
  type TeamDraftPlan,
} from "../lib/tauri";
import { resolveChampion, type ChampionIndex } from "../lib/champions";
import { ChampionAvatar } from "../components/ChampionAvatar";

interface DraftViewProps {
  gameflowPhase: string;
  championIndex: ChampionIndex;
}

const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

export function DraftView({ gameflowPhase, championIndex }: DraftViewProps) {
  const [session, setSession] = useState<SanitizedChampSelect | null>(null);
  const [role, setRole] = useState("MIDDLE");
  const [analyzedRole, setAnalyzedRole] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<DraftCandidate[]>([]);
  const [teamPlans, setTeamPlans] = useState<TeamDraftPlan[]>([]);
  const [selectedBuild, setSelectedBuild] = useState<DynamicBuildRecommendation | null>(null);
  const [aiNote, setAiNote] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const resolveChamp = (id: number, keyOrName?: string): ChampionCatalogEntry | null =>
    resolveChampion(championIndex, id, keyOrName);

  async function refresh(overrideRole?: string) {
    setLoading(true);
    setError(null);
    setStatus(null);
    try {
      const data = await getLiveChampSelect();
      setSession(data);
      const effectiveRole = overrideRole || data?.assigned_position || role;
      setRole(effectiveRole);
      const allies: Array<[number, string]> = (data?.my_team ?? [])
        .filter((s) => !s.is_local_player && s.champion_id > 0)
        .map((s) => [s.champion_id, s.assigned_position]);
      const enemies: Array<[number, string]> = (data?.their_team ?? [])
        .filter((s) => s.champion_id > 0)
        .map((s) => [s.champion_id, s.assigned_position]);
      const bans = [...(data?.ally_bans ?? []), ...(data?.enemy_bans ?? [])];
      let recs: DraftCandidate[];
      try {
        recs = await getDraftRecommendations(effectiveRole, allies, enemies, bans);
      } catch (firstErr) {
        if (String(firstErr).includes("snapshot")) {
          setStatus("No había snapshot local; buscando última versión en GitHub...");
          const syncRes = await (await import("../lib/tauri")).triggerSnapshotSync();
          if (syncRes.status === "Updated" || syncRes.status === "UpToDate") {
            setStatus(`Snapshot listo (${syncRes.meta?.patch ?? "ok"}). Calculando draft...`);
            recs = await getDraftRecommendations(effectiveRole, allies, enemies, bans);
          } else {
            setStatus(null);
            throw new Error(
              "Aún no hay snapshot publicado o no se pudo descargar. Revisa Ajustes → Actualizar snapshot en unos minutos (el workflow diario de GitHub lo publica en 'snapshot-latest')."
            );
          }
        } else {
          throw firstErr;
        }
      }
      setCandidates(recs);
      setAnalyzedRole(effectiveRole);
      setSelectedBuild(null);

      const premades = (data?.my_team ?? []).filter(
        (s) => s.premade_riot_id || s.is_local_player
      );
      if (premades.length >= 2 && data) {
        const plans = await getPremadeTeamPlans(
          premades.map((s) => ({
            riot_id: s.is_local_player ? "Tú" : s.premade_riot_id ?? s.label,
            role: s.assigned_position || effectiveRole,
            mastery: {},
          })),
          allies,
          enemies,
          bans
        );
        setTeamPlans(plans);
      } else {
        setTeamPlans([]);
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  async function handleInspectBuild(cand: DraftCandidate) {
    setError(null);
    setStatus(null);
    try {
      const enemyTeamIds = (session?.their_team ?? [])
        .map((s) => s.champion_id)
        .filter((id) => id > 0);
      const laneEnemy =
        session?.their_team.find((s) => s.assigned_position === role)?.champion_id ?? null;
      const build = await getDynamicBuild(cand.champ_id, role, laneEnemy || null, enemyTeamIds);
      setSelectedBuild(build);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleImportRunes() {
    if (!selectedBuild) return;
    setError(null);
    setStatus(null);
    try {
      const pages = JSON.parse(selectedBuild.rune_pages_json) as Array<{
        runes?: {
          primary_style?: number;
          secondary_style?: number;
          primary_perks?: number[];
          secondary_perks?: number[];
          stat_perks?: number[];
        };
      }>;
      const first = pages[0]?.runes;
      if (!first?.primary_style || !first.secondary_style) {
        setError("Esta build no contiene una página de runas completa todavía.");
        return;
      }
      const res = await importLolCoachRunes({
        primary_style_id: first.primary_style,
        sub_style_id: first.secondary_style,
        selected_perk_ids: [
          ...(first.primary_perks ?? []),
          ...(first.secondary_perks ?? []),
          ...(first.stat_perks ?? []),
        ],
      });
      setStatus(`Página '${res.page_name}' (${res.action}) lista en tu cliente de LoL.`);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleExplainWithAi() {
    if (candidates.length === 0) return;
    setLoading(true);
    setError(null);
    try {
      const reply = await askGeminiCoach("draft", {
        role,
        top_candidates: candidates.slice(0, 3),
        build_notes: selectedBuild?.situational_notes ?? [],
      });
      setAiNote(reply);
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }

  const buildChamp = selectedBuild ? resolveChamp(selectedBuild.champ_id) : null;

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
      <div className="panel-header" style={{ marginBottom: 0 }}>
        <div>
          <h1>Draft y builds</h1>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            Estado actual: <span className="mono">{gameflowPhase}</span>. Funciona en vivo con LCU o
            como simulador por rol cuando el cliente está cerrado.
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <select
            className="input"
            value={role}
            onChange={(e) => {
              const nextRole = e.target.value;
              setRole(nextRole);
              if (candidates.length > 0) {
                void refresh(nextRole);
              }
            }}
          >
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="btn btn-primary btn-glow"
            onClick={() => void refresh(role)}
            disabled={loading}
          >
            <RefreshCw size={15} />
            {loading ? "Calculando..." : "Analizar draft"}
          </button>
          {candidates.length > 0 && (
            <button type="button" className="btn" onClick={handleExplainWithAi} disabled={loading}>
              <Sparkles size={15} />
              Explicar con IA
            </button>
          )}
        </div>
      </div>

      {error && (
        <div className="banner">
          <span>{error}</span>
        </div>
      )}
      {status && (
        <div className="panel" style={{ padding: "10px 14px", borderColor: "oklch(38% 0.09 152)" }}>
          <span style={{ color: "var(--live)" }}>{status}</span>
        </div>
      )}
      {aiNote && (
        <section className="panel view-enter">
          <div className="panel-header">
            <h3>Explicación IA (Gemini)</h3>
          </div>
          <p style={{ whiteSpace: "pre-line", margin: 0 }}>{aiNote}</p>
        </section>
      )}

      {candidates.length > 0 && (
        <section className="panel view-enter">
          <div className="panel-header">
            <h3>Top recomendaciones ({analyzedRole ?? role})</h3>
            <span className="subtle mono" style={{ fontSize: 12 }}>
              Empirical-Bayes · Pro + High-Elo + Personal
            </span>
          </div>
          <table className="table-clean">
            <thead>
              <tr>
                <th>Campeón</th>
                <th>Score</th>
                <th>Counter</th>
                <th>Sinergia</th>
                <th>Meta</th>
                <th>Personal</th>
                <th>Confianza</th>
                <th>Build</th>
              </tr>
            </thead>
            <tbody>
              {candidates.map((c, idx) => {
                const ch = resolveChamp(c.champ_id, c.name);
                return (
                  <tr key={c.champ_id}>
                    <td>
                      <div className="champ-cell">
                        <ChampionAvatar
                          champion={ch}
                          fallbackName={c.name}
                          size={38}
                          ring={idx === 0 ? "accent" : "none"}
                        />
                        <div>
                          <strong>{ch?.name ?? c.name}</strong>
                          <div className="subtle mono" style={{ fontSize: 11 }}>
                            {c.damage_hint} · {c.sources.join(" / ")}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td className="mono" style={{ color: "var(--accent)", fontWeight: 600 }}>
                      <span className="score-bar">
                        <span className="score-bar-fill" style={{ width: `${Math.min(100, c.total_score)}%` }} />
                      </span>
                      {c.total_score}
                    </td>
                    <td className="mono">{c.counter_score}</td>
                    <td className="mono">{c.synergy_score}</td>
                    <td className="mono">{c.meta_score}</td>
                    <td className="mono">{c.personal_score}</td>
                    <td className="mono muted">
                      {c.confidence} ({c.games_sample})
                    </td>
                    <td>
                      <button type="button" className="btn" onClick={() => handleInspectBuild(c)}>
                        Ver build
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </section>
      )}

      {teamPlans.length > 0 && (
        <section className="panel view-enter">
          <div className="panel-header">
            <h3>Planes Flex / Clash para tu premade</h3>
            <span className="subtle mono" style={{ fontSize: 12 }}>
              Top {teamPlans.length} combinaciones sin repetir campeones
            </span>
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
            {teamPlans.map((plan, idx) => (
              <div
                key={idx}
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  padding: "10px 14px",
                  borderRadius: "var(--radius-md)",
                  background: "var(--bg)",
                  border: "1px solid var(--border)",
                  gap: 12,
                  flexWrap: "wrap",
                }}
              >
                <div style={{ display: "flex", gap: 16, flexWrap: "wrap" }}>
                  {plan.assignments.map((a) => {
                    const ch = resolveChamp(a.champ_id, a.champ_name);
                    return (
                      <div key={`${a.riot_id}-${a.champ_id}`} className="champ-cell">
                        <ChampionAvatar champion={ch} fallbackName={a.champ_name} size={30} />
                        <span className="mono" style={{ fontSize: 12 }}>
                          {a.riot_id} ({a.role}): <strong>{ch?.name ?? a.champ_name}</strong>
                        </span>
                      </div>
                    );
                  })}
                </div>
                <strong className="mono" style={{ color: "var(--accent)", fontSize: 15 }}>
                  {plan.total_score}
                </strong>
              </div>
            ))}
          </div>
        </section>
      )}

      {selectedBuild && (
        <section className="build-splash-banner view-enter">
          {buildChamp && (
            <div
              className="build-splash-bg"
              style={{ backgroundImage: `url(${buildChamp.splash_url})` }}
            />
          )}
          <div className="build-splash-content">
            <div className="champ-cell">
              <ChampionAvatar champion={buildChamp} size={52} ring="accent" />
              <div>
                <h3>Build dinámica · {buildChamp?.name ?? `Champ #${selectedBuild.champ_id}`}</h3>
                <span className="subtle mono" style={{ fontSize: 12 }}>
                  {selectedBuild.source_scope} · {selectedBuild.winrate}% WR ({selectedBuild.games} partidas)
                </span>
                {selectedBuild.situational_notes.length > 0 && (
                  <ul style={{ margin: "6px 0 0 16px", padding: 0, fontSize: 12 }}>
                    {selectedBuild.situational_notes.map((n) => (
                      <li key={n}>{n}</li>
                    ))}
                  </ul>
                )}
              </div>
            </div>
            <button type="button" className="btn btn-primary btn-glow" onClick={handleImportRunes}>
              Importar runas a LoLCoach
            </button>
          </div>
        </section>
      )}

      {session && (
        <div className="grid-2 view-enter">
          <section className="panel">
            <div className="panel-header">
              <h3>Tu equipo (LCU)</h3>
              <span className="mono subtle" style={{ fontSize: 12 }}>
                Rol: {session.assigned_position || "—"}
              </span>
            </div>
            <table className="table-clean">
              <thead>
                <tr>
                  <th>Jugador</th>
                  <th>Rol</th>
                  <th>Campeón</th>
                </tr>
              </thead>
              <tbody>
                {session.my_team.map((slot) => {
                  const ch = slot.champion_id > 0 ? resolveChamp(slot.champion_id) : null;
                  return (
                    <tr key={slot.cell_id}>
                      <td>
                        {slot.premade_riot_id ? (
                          <strong style={{ color: "var(--accent)" }}>{slot.premade_riot_id}</strong>
                        ) : (
                          slot.label
                        )}
                      </td>
                      <td className="mono muted">{slot.assigned_position || "—"}</td>
                      <td>
                        {slot.champion_id > 0 ? (
                          <div className="champ-cell">
                            <ChampionAvatar champion={ch} size={28} />
                            <span>{ch?.name ?? `#${slot.champion_id}`}</span>
                          </div>
                        ) : (
                          <span className="subtle">Eligiendo...</span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </section>

          <section className="panel">
            <div className="panel-header">
              <h3>Equipo rival</h3>
              <span className="mono subtle" style={{ fontSize: 12 }}>
                Bans: {session.enemy_bans.length}
              </span>
            </div>
            <table className="table-clean">
              <thead>
                <tr>
                  <th>Slot</th>
                  <th>Campeón</th>
                </tr>
              </thead>
              <tbody>
                {session.their_team.map((slot) => {
                  const ch = slot.champion_id > 0 ? resolveChamp(slot.champion_id) : null;
                  return (
                    <tr key={slot.cell_id}>
                      <td>{slot.label}</td>
                      <td>
                        {slot.champion_id > 0 ? (
                          <div className="champ-cell">
                            <ChampionAvatar champion={ch} size={28} />
                            <span>{ch?.name ?? `#${slot.champion_id}`}</span>
                          </div>
                        ) : (
                          <span className="subtle">Eligiendo...</span>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </section>
        </div>
      )}
    </div>
  );
}
