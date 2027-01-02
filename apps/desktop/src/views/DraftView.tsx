import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw, Sparkles, Download, ShieldAlert, X, Plus } from "lucide-react";
import type { ChampionCatalogEntry, SanitizedChampSelect } from "../lib/types";
import {
  askGeminiCoach,
  getDraftInsights,
  getDraftRecommendations,
  getDynamicBuild,
  getLiveChampSelect,
  getPremadeTeamPlans,
  importFullLoadout,
  triggerSnapshotSync,
  type BuildOption,
  type DraftCandidate,
  type DraftInsights,
  type DynamicBuildRecommendation,
  type LoadoutAssets,
  type TeamDraftPlan,
} from "../lib/tauri";
import { formatRole } from "../lib/format";
import { describeStatShard, RUNE_TREE_NAMES } from "../lib/runes";
import { resolveChampion, type ChampionIndex } from "../lib/champions";
import { ChampionAvatar } from "../components/ChampionAvatar";
import { AiCoachCard } from "../components/AiCoachCard";

interface DraftViewProps {
  mode: "live" | "simulator";
  gameflowPhase: string;
  liveSession: SanitizedChampSelect | null;
  championIndex: ChampionIndex;
  loadoutAssets: LoadoutAssets | null;
  flashKey: "D" | "F";
  onChangeFlashKey: (key: "D" | "F") => Promise<void>;
}

const ROLES = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

function orderSpellsForDisplay(spells: number[], flashKey: "D" | "F"): number[] {
  if (spells.length < 2) return spells;
  const [a, b] = spells;
  if (a === 4) return flashKey === "D" ? [a, b] : [b, a];
  if (b === 4) return flashKey === "D" ? [b, a] : [a, b];
  return [a, b];
}

export function DraftView({
  mode,
  gameflowPhase,
  liveSession,
  championIndex,
  loadoutAssets,
  flashKey,
  onChangeFlashKey,
}: DraftViewProps) {
  const [session, setSession] = useState<SanitizedChampSelect | null>(liveSession);
  const [role, setRole] = useState(liveSession?.assigned_position || "MIDDLE");
  const [analyzedRole, setAnalyzedRole] = useState<string | null>(null);
  const [candidates, setCandidates] = useState<DraftCandidate[]>([]);
  const [insights, setInsights] = useState<DraftInsights | null>(null);
  const [teamPlans, setTeamPlans] = useState<TeamDraftPlan[]>([]);
  const [selectedBuild, setSelectedBuild] = useState<DynamicBuildRecommendation | null>(null);
  const [aiNote, setAiNote] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [importingOpt, setImportingOpt] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Interactive 5v5 simulator state (used when mode === "simulator").
  const [simChampId, setSimChampId] = useState<number>(0);
  const [simPickRole, setSimPickRole] = useState<string>("TOP");
  const [simAllies, setSimAllies] = useState<Array<{ champ_id: number; role: string }>>([]);
  const [simEnemies, setSimEnemies] = useState<Array<{ champ_id: number; role: string }>>([]);
  const [simBans, setSimBans] = useState<number[]>([]);

  const sortedCatalog = useMemo(
    () => [...championIndex.byId.values()].sort((a, b) => a.name.localeCompare(b.name)),
    [championIndex]
  );

  const buildSimSession = useCallback(
    (
      alliesList: Array<{ champ_id: number; role: string }>,
      enemiesList: Array<{ champ_id: number; role: string }>,
      bansList: number[],
      targetRole: string
    ): SanitizedChampSelect => ({
      local_cell_id: 0,
      assigned_position: targetRole,
      ally_bans: bansList,
      enemy_bans: [],
      my_team: [
        {
          cell_id: 0,
          champion_id: 0,
          assigned_position: targetRole,
          label: "Tú",
          is_local_player: true,
          premade_riot_id: null,
        },
        ...alliesList.map((a, idx) => ({
          cell_id: idx + 1,
          champion_id: a.champ_id,
          assigned_position: a.role,
          label: `Aliado ${idx + 1}`,
          is_local_player: false,
          premade_riot_id: null,
        })),
      ],
      their_team: enemiesList.map((e, idx) => ({
        cell_id: 10 + idx,
        champion_id: e.champ_id,
        assigned_position: e.role,
        label: `Rival ${idx + 1}`,
        is_local_player: false,
        premade_riot_id: null,
      })),
    }),
    []
  );

  const resolveChamp = useCallback(
    (id: number, keyOrName?: string): ChampionCatalogEntry | null =>
      resolveChampion(championIndex, id, keyOrName),
    [championIndex]
  );

  const runAnalysis = useCallback(
    async (activeSession: SanitizedChampSelect | null, overrideRole?: string) => {
      setLoading(true);
      setError(null);
      try {
        const effectiveRole =
          overrideRole || activeSession?.assigned_position || role;
        setRole(effectiveRole);

        const allies: Array<[number, string]> = (activeSession?.my_team ?? [])
          .filter((s) => !s.is_local_player && s.champion_id > 0)
          .map((s) => [s.champion_id, s.assigned_position]);
        const allAllyIds = (activeSession?.my_team ?? [])
          .map((s) => s.champion_id)
          .filter((id) => id > 0);
        const enemies: Array<[number, string]> = (activeSession?.their_team ?? [])
          .filter((s) => s.champion_id > 0)
          .map((s) => [s.champion_id, s.assigned_position]);
        const allEnemyIds = enemies.map(([id]) => id);
        const bans = [
          ...(activeSession?.ally_bans ?? []),
          ...(activeSession?.enemy_bans ?? []),
        ];

        let recs: DraftCandidate[];
        try {
          recs = await getDraftRecommendations(effectiveRole, allies, enemies, bans);
        } catch (firstErr) {
          if (String(firstErr).includes("snapshot")) {
            setStatus("Buscando último snapshot en GitHub...");
            const syncRes = await triggerSnapshotSync();
            if (syncRes.status === "Updated" || syncRes.status === "UpToDate") {
              setStatus(`Snapshot listo (${syncRes.meta?.patch ?? "ok"}).`);
              recs = await getDraftRecommendations(effectiveRole, allies, enemies, bans);
            } else {
              throw new Error(
                "Aún no hay snapshot local. Revisa Ajustes → Actualizar snapshot."
              );
            }
          } else {
            throw firstErr;
          }
        }
        setCandidates(recs);
        setAnalyzedRole(effectiveRole);

        const localPick = activeSession?.my_team.find((s) => s.is_local_player)?.champion_id ?? 0;
        const ins = await getDraftInsights(
          allAllyIds,
          allEnemyIds,
          bans,
          effectiveRole,
          localPick > 0 ? localPick : null
        );
        setInsights(ins);
        const laneEnemy =
          activeSession?.their_team.find((s) => s.assigned_position === effectiveRole)
            ?.champion_id ?? null;
        if (localPick > 0) {
          const build = await getDynamicBuild(
            localPick,
            effectiveRole,
            laneEnemy || null,
            allEnemyIds
          );
          setSelectedBuild(build);
        }

        const premades = (activeSession?.my_team ?? []).filter(
          (s) => s.premade_riot_id || s.is_local_player
        );
        if (premades.length >= 2 && activeSession) {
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
    },
    [role]
  );

  // Sync automatically whenever the live LCU champ-select session changes.
  useEffect(() => {
    if (mode === "live" && liveSession) {
      setSession(liveSession);
      void runAnalysis(liveSession, liveSession.assigned_position || undefined);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, liveSession]);

  async function handleManualRefresh(nextRole?: string) {
    setStatus(null);
    const targetRole = nextRole ?? role;
    if (mode === "live") {
      const current = await getLiveChampSelect().catch(() => null);
      setSession(current);
      await runAnalysis(current, targetRole);
    } else {
      const simSession = buildSimSession(simAllies, simEnemies, simBans, targetRole);
      setSession(simSession);
      await runAnalysis(simSession, targetRole);
    }
  }

  function addSimChamp(bucket: "ally" | "enemy" | "ban") {
    const cid = simChampId || sortedCatalog[0]?.champ_id || 0;
    if (cid <= 0) return;
    if (simAllies.some((a) => a.champ_id === cid) || simEnemies.some((e) => e.champ_id === cid) || simBans.includes(cid)) {
      return;
    }
    let nextAllies = simAllies;
    let nextEnemies = simEnemies;
    let nextBans = simBans;
    if (bucket === "ally" && simAllies.length < 4) {
      nextAllies = [...simAllies, { champ_id: cid, role: simPickRole }];
      setSimAllies(nextAllies);
    } else if (bucket === "enemy" && simEnemies.length < 5) {
      nextEnemies = [...simEnemies, { champ_id: cid, role: simPickRole }];
      setSimEnemies(nextEnemies);
    } else if (bucket === "ban" && simBans.length < 10) {
      nextBans = [...simBans, cid];
      setSimBans(nextBans);
    } else {
      return;
    }
    const simSession = buildSimSession(nextAllies, nextEnemies, nextBans, role);
    setSession(simSession);
    void runAnalysis(simSession, role);
  }

  function removeSimChamp(bucket: "ally" | "enemy" | "ban", cid: number) {
    const nextAllies = bucket === "ally" ? simAllies.filter((a) => a.champ_id !== cid) : simAllies;
    const nextEnemies = bucket === "enemy" ? simEnemies.filter((e) => e.champ_id !== cid) : simEnemies;
    const nextBans = bucket === "ban" ? simBans.filter((b) => b !== cid) : simBans;
    setSimAllies(nextAllies);
    setSimEnemies(nextEnemies);
    setSimBans(nextBans);
    const simSession = buildSimSession(nextAllies, nextEnemies, nextBans, role);
    setSession(simSession);
    void runAnalysis(simSession, role);
  }

  function clearSimulator() {
    setSimAllies([]);
    setSimEnemies([]);
    setSimBans([]);
    setSession(null);
    setCandidates([]);
    setInsights(null);
    setSelectedBuild(null);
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
      if (!build) {
        setError(`Aún no hay suficientes partidas para builds de ${cand.name} en ${formatRole(role)}.`);
      }
      setSelectedBuild(build);
      // Also fetch champ-specific counter bans for the selected champion.
      const allAllyIds = (session?.my_team ?? []).map((s) => s.champion_id).filter((id) => id > 0);
      const bans = [...(session?.ally_bans ?? []), ...(session?.enemy_bans ?? [])];
      const ins = await getDraftInsights(allAllyIds, enemyTeamIds, bans, role, cand.champ_id);
      setInsights(ins);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleImportOption(opt: BuildOption, scope: "all" | "runes" | "items" = "all") {
    if (!selectedBuild) return;
    setImportingOpt(opt.option_index);
    setError(null);
    setStatus(null);
    try {
      const champName = resolveChamp(selectedBuild.champ_id)?.name ?? `Champ #${selectedBuild.champ_id}`;
      const runesPayload =
        (scope === "all" || scope === "runes") && opt.runes
          ? {
              primary_style_id: opt.runes.primary_style,
              sub_style_id: opt.runes.secondary_style,
              selected_perk_ids: [
                ...opt.runes.primary_perks,
                ...opt.runes.secondary_perks,
                ...opt.runes.stat_perks,
              ],
            }
          : null;
      const spellsPayload: [number, number] | null =
        scope === "all" && opt.spells.length >= 2 ? [opt.spells[0], opt.spells[1]] : null;
      const itemSetPayload =
        (scope === "all" || scope === "items") &&
        (opt.core_items.length > 0 || opt.alternate_items.length > 0)
          ? {
              champ_id: selectedBuild.champ_id,
              title: `LoL AI Coach · ${champName} (${opt.label})`,
              starting_items: opt.starting_items,
              core_items: opt.core_items,
              alternate_items: opt.alternate_items.map((a) => a.item_id),
              potions_optionals: opt.potions_optionals,
              situational_items: opt.situational_items,
            }
          : null;

      const res = await importFullLoadout({
        runes: runesPayload,
        spells: spellsPayload,
        itemSet: itemSetPayload,
        flashKey,
      });

      const okParts = [res.runes, res.spells, res.item_set].filter(Boolean);
      if (okParts.length > 0) {
        setStatus(`Opción #${opt.option_index} importada: ${okParts.join(" · ")}`);
      }
      if (res.warnings.length > 0) {
        setError(res.warnings.join("  |  "));
      }
    } catch (err) {
      setError(String(err));
    } finally {
      setImportingOpt(null);
    }
  }

  async function handleExplainWithAi() {
    if (candidates.length === 0) return;
    setLoading(true);
    setError(null);
    try {
      const reply = await askGeminiCoach("draft", {
        role: analyzedRole ?? role,
        win_prob: insights?.estimated_win_prob,
        alerts: insights?.alerts ?? [],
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
  const allyTotal = Math.max(
    1,
    (insights?.ally_profile.ap ?? 0) +
      (insights?.ally_profile.ad ?? 0) +
      (insights?.ally_profile.hybrid ?? 0)
  );
  const enemyTotal = Math.max(
    1,
    (insights?.enemy_profile.ap ?? 0) +
      (insights?.enemy_profile.ad ?? 0) +
      (insights?.enemy_profile.hybrid ?? 0)
  );

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="panel-header" style={{ marginBottom: 0 }}>
        <div>
          <h1 style={{ display: "flex", alignItems: "center", gap: 10 }}>
            {mode === "live" ? "Draft en vivo" : "Simulador y Builds"}
            {mode === "live" && (
              <span className="status-pill live mono" style={{ fontSize: 11 }}>
                <span className="dot live" />
                EN VIVO · Auto-sync
              </span>
            )}
          </h1>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            {mode === "live"
              ? "Detecta automáticamente bans, picks y tu rol en el cliente de LoL y recalcula al instante."
              : `Estado del cliente: ${gameflowPhase}. Consulta tier/builds por rol o importa runas e ítems fuera de partida.`}
          </p>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <select
            className="input"
            value={role}
            onChange={(e) => {
              const nextRole = e.target.value;
              setRole(nextRole);
              void handleManualRefresh(nextRole);
            }}
          >
            {ROLES.map((r) => (
              <option key={r} value={r}>
                {formatRole(r)}
              </option>
            ))}
          </select>
          <div
            className="status-pill mono"
            style={{ gap: 4, padding: "4px 6px" }}
            title="Tecla donde prefieres Destello (Flash)"
          >
            <span className="subtle" style={{ fontSize: 11, marginRight: 2 }}>Flash:</span>
            {(["D", "F"] as const).map((k) => (
              <button
                key={k}
                type="button"
                className={`btn ${flashKey === k ? "btn-primary" : ""}`}
                style={{ padding: "2px 8px", fontSize: 11 }}
                onClick={() => void onChangeFlashKey(k)}
              >
                {k}
              </button>
            ))}
          </div>
          <button
            type="button"
            className="btn btn-primary btn-glow"
            onClick={() => void handleManualRefresh(role)}
            disabled={loading}
          >
            <RefreshCw size={15} />
            {loading ? "Calculando..." : "Analizar"}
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
        <div className="banner" style={{ marginBottom: 0 }}>
          <span>{error}</span>
        </div>
      )}
      {status && (
        <div
          className="panel"
          style={{ padding: "10px 14px", borderColor: "oklch(38% 0.09 152)" }}
        >
          <span style={{ color: "var(--live)" }}>{status}</span>
        </div>
      )}

      {/* Interactive 5v5 Draft Simulator Controls */}
      {mode === "simulator" && (
        <section className="panel" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
          <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
            <select
              className="input"
              style={{ minWidth: 170 }}
              value={simChampId || sortedCatalog[0]?.champ_id || 0}
              onChange={(e) => setSimChampId(Number(e.target.value))}
              aria-label="Seleccionar campeón para simular"
            >
              {sortedCatalog.map((ch) => (
                <option key={ch.champ_id} value={ch.champ_id}>
                  {ch.name} ({ch.damage_hint})
                </option>
              ))}
            </select>
            <select
              className="input"
              value={simPickRole}
              onChange={(e) => setSimPickRole(e.target.value)}
              aria-label="Rol del campeón simulado"
            >
              {ROLES.map((r) => (
                <option key={r} value={r}>
                  {formatRole(r)}
                </option>
              ))}
            </select>
            <button type="button" className="btn" onClick={() => addSimChamp("ally")} disabled={simAllies.length >= 4}>
              <Plus size={14} /> Aliado ({simAllies.length}/4)
            </button>
            <button type="button" className="btn" onClick={() => addSimChamp("enemy")} disabled={simEnemies.length >= 5}>
              <Plus size={14} /> Rival ({simEnemies.length}/5)
            </button>
            <button type="button" className="btn" onClick={() => addSimChamp("ban")} disabled={simBans.length >= 10}>
              <Plus size={14} /> Ban ({simBans.length}/10)
            </button>
            {(simAllies.length > 0 || simEnemies.length > 0 || simBans.length > 0) && (
              <button type="button" className="btn" onClick={clearSimulator}>
                Limpiar
              </button>
            )}
          </div>
          {(simAllies.length > 0 || simEnemies.length > 0 || simBans.length > 0) && (
            <div style={{ display: "flex", gap: 14, flexWrap: "wrap", fontSize: 12 }}>
              {simAllies.length > 0 && (
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                  <span className="subtle mono">Aliados:</span>
                  {simAllies.map((a) => (
                    <button
                      key={`sa-${a.champ_id}`}
                      type="button"
                      className="status-pill live"
                      style={{ cursor: "pointer", gap: 4, padding: "2px 6px" }}
                      onClick={() => removeSimChamp("ally", a.champ_id)}
                      title="Quitar aliado"
                    >
                      <ChampionAvatar champion={resolveChamp(a.champ_id)} size={18} />
                      <span>{formatRole(a.role)}</span>
                      <X size={11} />
                    </button>
                  ))}
                </div>
              )}
              {simEnemies.length > 0 && (
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                  <span className="subtle mono">Rivales:</span>
                  {simEnemies.map((e) => (
                    <button
                      key={`se-${e.champ_id}`}
                      type="button"
                      className="status-pill warn"
                      style={{ cursor: "pointer", gap: 4, padding: "2px 6px" }}
                      onClick={() => removeSimChamp("enemy", e.champ_id)}
                      title="Quitar rival"
                    >
                      <ChampionAvatar champion={resolveChamp(e.champ_id)} size={18} ring="danger" />
                      <span>{formatRole(e.role)}</span>
                      <X size={11} />
                    </button>
                  ))}
                </div>
              )}
              {simBans.length > 0 && (
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                  <span className="subtle mono">Bans:</span>
                  {simBans.map((bid) => (
                    <button
                      key={`sb-${bid}`}
                      type="button"
                      className="status-pill"
                      style={{ cursor: "pointer", gap: 4, padding: "2px 6px" }}
                      onClick={() => removeSimChamp("ban", bid)}
                      title="Quitar ban"
                    >
                      <ChampionAvatar champion={resolveChamp(bid)} size={18} ring="danger" />
                      <X size={11} />
                    </button>
                  ))}
                </div>
              )}
            </div>
          )}
        </section>
      )}

      {/* iTero-style Live Composition Insights Strip */}
      {insights && (
        <section className="panel view-enter">
          <div className="insights-grid">
            <div>
              <span className="stat-label">Probabilidad estimada</span>
              <div className="stat-value mono" style={{ color: "var(--accent)", fontSize: 26 }}>
                {insights.estimated_win_prob}%
              </div>
              <span className="subtle" style={{ fontSize: 11 }}>
                Basada en matchups y balance AD/AP
              </span>
            </div>

            <div>
              <span className="stat-label">Daño aliado (Frontline: {insights.ally_profile.frontline})</span>
              <div className="dmg-bar">
                <div
                  className="dmg-seg-ad"
                  style={{ width: `${(insights.ally_profile.ad / allyTotal) * 100}%` }}
                />
                <div
                  className="dmg-seg-ap"
                  style={{ width: `${(insights.ally_profile.ap / allyTotal) * 100}%` }}
                />
                <div
                  className="dmg-seg-hyb"
                  style={{ width: `${(insights.ally_profile.hybrid / allyTotal) * 100}%` }}
                />
              </div>
              <span className="mono subtle" style={{ fontSize: 11 }}>
                AD {insights.ally_profile.ad} · AP {insights.ally_profile.ap} · HYB{" "}
                {insights.ally_profile.hybrid}
              </span>
            </div>

            <div>
              <span className="stat-label">Daño rival (Frontline: {insights.enemy_profile.frontline})</span>
              <div className="dmg-bar">
                <div
                  className="dmg-seg-ad"
                  style={{ width: `${(insights.enemy_profile.ad / enemyTotal) * 100}%` }}
                />
                <div
                  className="dmg-seg-ap"
                  style={{ width: `${(insights.enemy_profile.ap / enemyTotal) * 100}%` }}
                />
                <div
                  className="dmg-seg-hyb"
                  style={{ width: `${(insights.enemy_profile.hybrid / enemyTotal) * 100}%` }}
                />
              </div>
              <span className="mono subtle" style={{ fontSize: 11 }}>
                AD {insights.enemy_profile.ad} · AP {insights.enemy_profile.ap} · HYB{" "}
                {insights.enemy_profile.hybrid}
              </span>
            </div>

            <div>
              <span className="stat-label">Bans generales ({formatRole(analyzedRole ?? role)})</span>
              <div style={{ display: "flex", gap: 6, marginTop: 6, flexWrap: "wrap" }}>
                {insights.suggested_bans.length === 0 ? (
                  <span className="subtle" style={{ fontSize: 12 }}>Sin bans sugeridos</span>
                ) : (
                  insights.suggested_bans.map((cid) => (
                    <ChampionAvatar
                      key={cid}
                      champion={resolveChamp(cid)}
                      size={30}
                      ring="danger"
                    />
                  ))
                )}
              </div>
              {insights.champ_bans.length > 0 && (
                <div style={{ marginTop: 10 }}>
                  <span className="stat-label" style={{ color: "var(--danger)" }}>
                    Bans vs tu pick
                  </span>
                  <div style={{ display: "flex", gap: 6, marginTop: 5, flexWrap: "wrap" }}>
                    {insights.champ_bans.map((ban) => (
                      <div
                        key={ban.champ_id}
                        style={{ display: "flex", alignItems: "center", gap: 4 }}
                        title={ban.reason}
                      >
                        <ChampionAvatar
                          champion={resolveChamp(ban.champ_id)}
                          size={28}
                          ring="danger"
                        />
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>

          {insights.alerts.length > 0 && (
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginTop: 12 }}>
              {insights.alerts.map((al) => (
                <span key={al} className="status-pill warn" style={{ fontSize: 12 }}>
                  <ShieldAlert size={13} />
                  {al}
                </span>
              ))}
            </div>
          )}
        </section>
      )}

      {/* Live Teams View */}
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
                      <td className="mono muted">{formatRole(slot.assigned_position)}</td>
                      <td>
                        {slot.champion_id > 0 ? (
                          <div className="champ-cell">
                            <ChampionAvatar
                              champion={ch}
                              size={30}
                              ring={slot.is_local_player ? "accent" : "live"}
                            />
                            <strong>{ch?.name ?? `#${slot.champion_id}`}</strong>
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
                            <ChampionAvatar champion={ch} size={30} ring="danger" />
                            <strong>{ch?.name ?? `#${slot.champion_id}`}</strong>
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

      {aiNote && (
        <AiCoachCard
          title="Briefing de Draft · Coach IA"
          subtitle="Gemini · Basado en KR/EUW/NA Master+, Pro y tu maestría"
          content={aiNote}
          onClose={() => setAiNote(null)}
        />
      )}

      {/* 3 Top Build & Rune Options with Item/Rune/Spell Icons + 1-Click Full Import */}
      {selectedBuild && (
        <section className="panel view-enter">
          <div className="build-splash-banner" style={{ marginBottom: 14 }}>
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
                  <h3>
                    3 Opciones Top · {buildChamp?.name ?? `Champ #${selectedBuild.champ_id}`}
                  </h3>
                  <span className="subtle mono" style={{ fontSize: 12 }}>
                    {selectedBuild.source_scope} · {selectedBuild.winrate}% WR ({selectedBuild.games}{" "}
                    partidas) · {formatRole(selectedBuild.role)}
                  </span>
                </div>
              </div>
              <button type="button" className="btn" onClick={() => setSelectedBuild(null)}>
                Cerrar
              </button>
            </div>
          </div>

          {selectedBuild.situational_notes.length > 0 && (
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", marginBottom: 14 }}>
              {selectedBuild.situational_notes.map((n) => (
                <span key={n} className="status-pill warn" style={{ fontSize: 12 }}>
                  {n}
                </span>
              ))}
            </div>
          )}

          {/* iTero-style Pre-Game Matchup Gameplan & Skill Order Cheatsheet */}
          <div className="gameplan-grid">
            <div className="gameplan-card">
              <h5>Plan de Partida</h5>
              <p>
                {selectedBuild.enemy_champ_id > 0
                  ? `Vs ${resolveChamp(selectedBuild.enemy_champ_id)?.name ?? "tu rival de línea"}: juega con las runas/ítems de la opción #1 (${selectedBuild.winrate}% WR en ${selectedBuild.games}p).`
                  : `Meta ${formatRole(selectedBuild.role)}: prioriza consistencia en fase de líneas (${selectedBuild.winrate}% WR en ${selectedBuild.games}p).`}
              </p>
            </div>
            <div className="gameplan-card">
              <h5>Orden de Habilidades</h5>
              <p>
                {selectedBuild.options[0]?.skill_order ? (
                  <span className="skill-order-badge mono">
                    MAX {selectedBuild.options[0].skill_order}
                  </span>
                ) : (
                  "Se llenará automáticamente con el próximo snapshot horario (SKILL_LEVEL_UP)."
                )}
              </p>
            </div>
            <div className="gameplan-card">
              <h5>Amenaza Principal</h5>
              <p>
                {insights && insights.enemy_profile.ap >= 3
                  ? "Composición rival muy AP — prioriza MR temprana y escudo mágico."
                  : insights && insights.enemy_profile.ad >= 3
                    ? "Composición rival muy AD — prioriza armadura/Tabis."
                    : insights && insights.enemy_profile.frontline >= 2
                      ? "Mucha frontline rival — prepara penetración porcentual."
                      : "Composición equilibrada — sigue el Item Build estándar."}
              </p>
            </div>
          </div>

          <div className="build-options-grid">
            {selectedBuild.options.map((opt) => (
              <article key={opt.option_index} className="build-option-card">
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", gap: 8 }}>
                  <div>
                    <span className="mono subtle" style={{ fontSize: 11 }}>
                      OPCIÓN #{opt.option_index} · {opt.games}p
                    </span>
                    <h4 style={{ marginTop: 2 }}>{opt.label}</h4>
                    {opt.skill_order && (
                      <span className="skill-order-badge mono" style={{ marginTop: 4 }}>
                        MAX {opt.skill_order}
                      </span>
                    )}
                  </div>
                  <div style={{ textAlign: "right" }}>
                    <span className="mono" style={{ color: "var(--live)", fontWeight: 700, display: "block" }}>
                      {opt.winrate}% WR
                    </span>
                    <span
                      className="mono"
                      style={{
                        fontSize: 11,
                        color:
                          opt.wpa_delta > 0
                            ? "var(--accent)"
                            : opt.wpa_delta < 0
                              ? "var(--danger)"
                              : "var(--fg-muted)",
                      }}
                      title="Win Probability Added (Empirical-Bayes del build principal vs baseline del campeón)"
                    >
                      {opt.wpa_delta === 0
                        ? "WPA base"
                        : `WPA ${opt.wpa_delta > 0 ? `+${opt.wpa_delta}` : opt.wpa_delta}%`}
                    </span>
                  </div>
                </div>

                {/* Summoner spells */}
                {opt.spells.length > 0 && (
                  <div className="asset-row">
                    <span className="asset-label">Hechizos (D / F)</span>
                    <div className="asset-icons">
                      {orderSpellsForDisplay(opt.spells, flashKey).map((sid, sidx) => {
                        const sp = loadoutAssets?.spells[sid];
                        const keyLbl = sidx === 0 ? "D" : "F";
                        return (
                          <div key={`${sid}-${keyLbl}`} style={{ position: "relative" }}>
                            <img
                              className="asset-icon"
                              src={sp?.icon_url}
                              alt={sp?.name ?? `Spell ${sid}`}
                              title={`${sp?.name ?? `Spell ${sid}`} (${keyLbl})`}
                            />
                            <span
                              className="mono"
                              style={{
                                position: "absolute",
                                right: -3,
                                bottom: -4,
                                fontSize: 9,
                                fontWeight: 700,
                                background: "var(--bg)",
                                border: "1px solid var(--border-strong)",
                                borderRadius: 3,
                                padding: "0 3px",
                              }}
                            >
                              {keyLbl}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Full iTero-style Rune Trees + Stat Shards */}
                {opt.runes && (
                  <div className="asset-row">
                    <span className="asset-label" style={{ display: "flex", justifyContent: "space-between", gap: 6 }}>
                      <span>
                        {RUNE_TREE_NAMES[opt.runes.primary_style] ?? "Primaria"} +{" "}
                        {RUNE_TREE_NAMES[opt.runes.secondary_style] ?? "Secundaria"}
                      </span>
                      {opt.runes.wins != null && opt.runes.games > 0 && (
                        <span className="mono subtle" style={{ fontSize: 10 }}>
                          {Math.round((opt.runes.wins / opt.runes.games) * 100)}% WR · {opt.runes.games}p
                        </span>
                      )}
                    </span>
                    <div className="rune-tree-box">
                      <div className="asset-icons">
                        {opt.runes.primary_perks.map((rid, pidx) => {
                          const rn = loadoutAssets?.runes[rid];
                          return rn ? (
                            <img
                              key={`p-${rid}`}
                              className={`asset-icon rune-icon ${pidx === 0 ? "keystone-icon" : ""}`}
                              src={rn.icon_url}
                              alt={rn.name}
                              title={rn.name}
                            />
                          ) : (
                            <span key={`p-${rid}`} className="asset-chip mono">
                              {rid}
                            </span>
                          );
                        })}
                        <span className="rune-divider" />
                        {opt.runes.secondary_perks.map((rid) => {
                          const rn = loadoutAssets?.runes[rid];
                          return rn ? (
                            <img
                              key={`s-${rid}`}
                              className="asset-icon rune-icon"
                              src={rn.icon_url}
                              alt={rn.name}
                              title={rn.name}
                            />
                          ) : (
                            <span key={`s-${rid}`} className="asset-chip mono">
                              {rid}
                            </span>
                          );
                        })}
                      </div>
                      {opt.runes.stat_perks.length > 0 && (
                        <div style={{ display: "flex", gap: 4, flexWrap: "wrap", marginTop: 5 }}>
                          {opt.runes.stat_perks.map((sid, idx) => {
                            const sh = describeStatShard(sid);
                            return (
                              <span
                                key={`sh-${idx}-${sid}`}
                                className="asset-chip mono"
                                title={sh.label}
                              >
                                {sh.short}
                              </span>
                            );
                          })}
                        </div>
                      )}
                      {opt.rune_note && (
                        <div style={{ fontSize: 11, color: "var(--accent)", marginTop: 5 }}>
                          {opt.rune_note}
                        </div>
                      )}
                    </div>
                  </div>
                )}

                {/* Block 1: Starting Items */}
                {opt.starting_items.length > 0 && (
                  <div className="asset-row">
                    <span className="asset-label">Starting Items</span>
                    <div className="asset-icons">
                      {opt.starting_items.map((iid, idx) => {
                        const it = loadoutAssets?.items[iid];
                        return (
                          <img
                            key={`start-${iid}-${idx}`}
                            className="asset-icon"
                            src={
                              it?.icon_url ??
                              `https://ddragon.leagueoflegends.com/cdn/${loadoutAssets?.patch ?? "16.24.1"}/img/item/${iid}.png`
                            }
                            alt={it?.name ?? `Item ${iid}`}
                            title={it?.name ?? `Item ${iid}`}
                          />
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Block 2: Item Build */}
                {opt.core_items.length > 0 && (
                  <div className="asset-row">
                    <span className="asset-label">Item Build</span>
                    <div className="asset-icons">
                      {opt.core_items.map((iid, idx) => {
                        const it = loadoutAssets?.items[iid];
                        return (
                          <img
                            key={`core-${iid}-${idx}`}
                            className="asset-icon"
                            src={
                              it?.icon_url ??
                              `https://ddragon.leagueoflegends.com/cdn/${loadoutAssets?.patch ?? "16.24.1"}/img/item/${iid}.png`
                            }
                            alt={it?.name ?? `Item ${iid}`}
                            title={it?.name ?? `Item ${iid}`}
                          />
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Block 3: Alternate Items (enemy-specific counters) */}
                {opt.alternate_items.length > 0 && (
                  <div className="asset-row">
                    <span className="asset-label">Alternate Items (vs enemigos)</span>
                    <div className="asset-icons">
                      {opt.alternate_items.map((alt, idx) => {
                        const it = loadoutAssets?.items[alt.item_id];
                        return (
                          <img
                            key={`alt-${alt.item_id}-${idx}`}
                            className="asset-icon"
                            src={
                              it?.icon_url ??
                              `https://ddragon.leagueoflegends.com/cdn/${loadoutAssets?.patch ?? "16.24.1"}/img/item/${alt.item_id}.png`
                            }
                            alt={it?.name ?? `Item ${alt.item_id}`}
                            title={`${it?.name ?? `Item ${alt.item_id}`} — ${alt.reason}`}
                          />
                        );
                      })}
                    </div>
                  </div>
                )}

                {/* Block 4: Potions & Optionals */}
                {opt.potions_optionals.length > 0 && (
                  <div className="asset-row">
                    <span className="asset-label">Potions & Optionals</span>
                    <div className="asset-icons">
                      {opt.potions_optionals.map((iid, idx) => {
                        const it = loadoutAssets?.items[iid];
                        return (
                          <img
                            key={`pot-${iid}-${idx}`}
                            className="asset-icon"
                            src={
                              it?.icon_url ??
                              `https://ddragon.leagueoflegends.com/cdn/${loadoutAssets?.patch ?? "16.24.1"}/img/item/${iid}.png`
                            }
                            alt={it?.name ?? `Item ${iid}`}
                            title={it?.name ?? `Item ${iid}`}
                          />
                        );
                      })}
                    </div>
                  </div>
                )}

                <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: "auto" }}>
                  <button
                    type="button"
                    className={`btn ${opt.option_index === 1 ? "btn-primary btn-glow" : ""}`}
                    style={{ width: "100%" }}
                    disabled={importingOpt === opt.option_index}
                    onClick={() => void handleImportOption(opt, "all")}
                  >
                    <Download size={14} />
                    {importingOpt === opt.option_index ? "Importando..." : "Importar Todo"}
                  </button>
                  <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "5px 8px", fontSize: 11 }}
                      disabled={importingOpt === opt.option_index || !opt.runes}
                      onClick={() => void handleImportOption(opt, "runes")}
                    >
                      Solo Runas
                    </button>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "5px 8px", fontSize: 11 }}
                      disabled={
                        importingOpt === opt.option_index ||
                        (opt.core_items.length === 0 && opt.alternate_items.length === 0)
                      }
                      onClick={() => void handleImportOption(opt, "items")}
                    >
                      Solo Ítems
                    </button>
                  </div>
                </div>
              </article>
            ))}
          </div>
        </section>
      )}

      {/* Ranked Pick Recommendations */}
      {candidates.length > 0 && (
        <section className="panel view-enter">
          <div className="panel-header">
            <h3>Top recomendaciones ({formatRole(analyzedRole ?? role)})</h3>
            <span className="subtle mono" style={{ fontSize: 12 }}>
              Empirical-Bayes · KR/EUW Master+ + Pro + Personal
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
                        <span
                          className="score-bar-fill"
                          style={{ width: `${Math.min(100, c.total_score)}%` }}
                        />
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
                      <button type="button" className="btn" onClick={() => void handleInspectBuild(c)}>
                        Ver 3 builds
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
    </div>
  );
}
