import { useState } from "react";
import { RefreshCw, Sparkles } from "lucide-react";
import type { SanitizedChampSelect } from "../lib/types";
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

interface DraftViewProps {
  gameflowPhase: string;
}

const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

export function DraftView({ gameflowPhase }: DraftViewProps) {
  const [session, setSession] = useState<SanitizedChampSelect | null>(null);
  const [role, setRole] = useState("MIDDLE");
  const [candidates, setCandidates] = useState<DraftCandidate[]>([]);
  const [teamPlans, setTeamPlans] = useState<TeamDraftPlan[]>([]);
  const [selectedBuild, setSelectedBuild] = useState<DynamicBuildRecommendation | null>(null);
  const [aiNote, setAiNote] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function refresh() {
    setLoading(true);
    setError(null);
    setStatus(null);
    try {
      const data = await getLiveChampSelect();
      setSession(data);
      const effectiveRole = data?.assigned_position || role;
      if (data?.assigned_position) setRole(data.assigned_position);
      const allies: Array<[number, string]> = (data?.my_team ?? [])
        .filter((s) => !s.is_local_player && s.champion_id > 0)
        .map((s) => [s.champion_id, s.assigned_position]);
      const enemies: Array<[number, string]> = (data?.their_team ?? [])
        .filter((s) => s.champion_id > 0)
        .map((s) => [s.champion_id, s.assigned_position]);
      const bans = [...(data?.ally_bans ?? []), ...(data?.enemy_bans ?? [])];
      const recs = await getDraftRecommendations(effectiveRole, allies, enemies, bans);
      setCandidates(recs);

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
          <select className="input" value={role} onChange={(e) => setRole(e.target.value)}>
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
          <button type="button" className="btn btn-primary" onClick={refresh} disabled={loading}>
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
        <section className="panel">
          <div className="panel-header">
            <h3>Explicación IA (Gemini)</h3>
          </div>
          <p style={{ whiteSpace: "pre-line", margin: 0 }}>{aiNote}</p>
        </section>
      )}

      {candidates.length > 0 && (
        <section className="panel">
          <div className="panel-header">
            <h3>Top recomendaciones ({role})</h3>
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
              {candidates.map((c) => (
                <tr key={c.champ_id}>
                  <td>
                    <strong>{c.name}</strong>
                    <div className="subtle mono" style={{ fontSize: 11 }}>
                      {c.damage_hint} · {c.sources.join(" / ")}
                    </div>
                  </td>
                  <td className="mono" style={{ color: "var(--accent)", fontWeight: 600 }}>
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
              ))}
            </tbody>
          </table>
        </section>
      )}

      {teamPlans.length > 0 && (
        <section className="panel">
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
                  padding: "8px 12px",
                  borderRadius: "var(--radius-sm)",
                  background: "var(--bg)",
                  border: "1px solid var(--border)",
                }}
              >
                <span className="mono" style={{ fontSize: 12 }}>
                  {plan.assignments
                    .map((a) => `${a.riot_id} (${a.role}): ${a.champ_name}`)
                    .join("  ·  ")}
                </span>
                <strong className="mono" style={{ color: "var(--accent)" }}>
                  {plan.total_score}
                </strong>
              </div>
            ))}
          </div>
        </section>
      )}

      {selectedBuild && (
        <section className="panel">
          <div className="panel-header">
            <div>
              <h3>Build dinámica (Champ #{selectedBuild.champ_id})</h3>
              <span className="subtle mono" style={{ fontSize: 12 }}>
                {selectedBuild.source_scope} · {selectedBuild.winrate}% WR ({selectedBuild.games} partidas)
              </span>
            </div>
            <button type="button" className="btn btn-primary" onClick={handleImportRunes}>
              Importar runas a LoLCoach
            </button>
          </div>
          {selectedBuild.situational_notes.length > 0 && (
            <ul style={{ margin: "0 0 10px 18px", padding: 0 }}>
              {selectedBuild.situational_notes.map((n) => (
                <li key={n}>{n}</li>
              ))}
            </ul>
          )}
        </section>
      )}

      {session && (
        <div className="grid-2">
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
                  <th>Champ ID</th>
                </tr>
              </thead>
              <tbody>
                {session.my_team.map((slot) => (
                  <tr key={slot.cell_id}>
                    <td>
                      {slot.premade_riot_id ? (
                        <strong style={{ color: "var(--accent)" }}>{slot.premade_riot_id}</strong>
                      ) : (
                        slot.label
                      )}
                    </td>
                    <td className="mono muted">{slot.assigned_position || "—"}</td>
                    <td className="mono">{slot.champion_id > 0 ? `#${slot.champion_id}` : "Eligiendo"}</td>
                  </tr>
                ))}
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
                  <th>Champ ID</th>
                </tr>
              </thead>
              <tbody>
                {session.their_team.map((slot) => (
                  <tr key={slot.cell_id}>
                    <td>{slot.label}</td>
                    <td className="mono">{slot.champion_id > 0 ? `#${slot.champion_id}` : "Eligiendo"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        </div>
      )}
    </div>
  );
}
