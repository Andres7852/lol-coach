import { useCallback, useEffect, useMemo, useState } from "react";
import { Search, Download, Trophy, TrendingUp, TrendingDown, Users } from "lucide-react";
import {
  getChampionDetail,
  getDynamicBuild,
  getTierList,
  importFullLoadout,
  type BuildOption,
  type ChampionDetail,
  type DynamicBuildRecommendation,
  type LoadoutAssets,
  type TierListEntry,
} from "../lib/tauri";
import { formatRole } from "../lib/format";
import { describeStatShard, RUNE_TREE_NAMES } from "../lib/runes";
import { resolveChampion, type ChampionIndex } from "../lib/champions";
import { ChampionAvatar } from "../components/ChampionAvatar";

interface TierListViewProps {
  championIndex: ChampionIndex;
  loadoutAssets: LoadoutAssets | null;
  flashKey: "D" | "F";
}

const ROLE_FILTERS = ["ALL", "TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"] as const;
const SOURCE_FILTERS = [
  { id: "GLOBAL_HIGH", label: "KR / EUW Master+" },
  { id: "LA1", label: "LAN (LA1)" },
  { id: "PRO", label: "Pro (Ligas)" },
] as const;

type SortKey = "score" | "winrate" | "pickrate" | "banrate" | "games";

function tierBadgeStyle(tier: string): React.CSSProperties {
  switch (tier) {
    case "S+":
      return { color: "var(--accent)", borderColor: "var(--accent)", background: "oklch(22% 0.045 78)" };
    case "S":
      return { color: "var(--live)", borderColor: "oklch(42% 0.09 152)", background: "oklch(18% 0.04 152)" };
    case "A":
      return { color: "oklch(78% 0.10 235)", borderColor: "oklch(42% 0.08 235)", background: "oklch(18% 0.03 235)" };
    case "C":
      return { color: "var(--danger)", borderColor: "oklch(40% 0.11 24)", background: "oklch(18% 0.04 24)" };
    default:
      return { color: "var(--fg-muted)", borderColor: "var(--border-strong)", background: "var(--bg)" };
  }
}

export function TierListView({ championIndex, loadoutAssets, flashKey }: TierListViewProps) {
  const [role, setRole] = useState<string>("ALL");
  const [source, setSource] = useState<string>("GLOBAL_HIGH");
  const [query, setQuery] = useState("");
  const [sortKey, setSortKey] = useState<SortKey>("score");
  const [rows, setRows] = useState<TierListEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const [selected, setSelected] = useState<TierListEntry | null>(null);
  const [detail, setDetail] = useState<ChampionDetail | null>(null);
  const [build, setBuild] = useState<DynamicBuildRecommendation | null>(null);
  const [importingOpt, setImportingOpt] = useState<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await getTierList(role, source, 120);
      setRows(data);
    } catch (err) {
      setError(String(err));
      setRows([]);
    } finally {
      setLoading(false);
    }
  }, [role, source]);

  useEffect(() => {
    void load();
  }, [load]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    const list = q
      ? rows.filter((r) => r.name.toLowerCase().includes(q) || r.damage_hint.toLowerCase().includes(q))
      : rows;
    return [...list].sort((a, b) => b[sortKey] - a[sortKey] || b.games - a.games);
  }, [rows, query, sortKey]);

  async function handleInspect(entry: TierListEntry) {
    setSelected(entry);
    setDetail(null);
    setBuild(null);
    setStatus(null);
    setError(null);
    try {
      const regionGroup = source === "LA1" ? "LA1" : "GLOBAL_HIGH";
      const [det, bld] = await Promise.all([
        getChampionDetail(entry.champ_id, entry.role, regionGroup),
        getDynamicBuild(entry.champ_id, entry.role, null, []),
      ]);
      setDetail(det);
      setBuild(bld);
    } catch (err) {
      setError(String(err));
    }
  }

  async function handleImport(opt: BuildOption) {
    if (!selected) return;
    setImportingOpt(opt.option_index);
    setError(null);
    setStatus(null);
    try {
      const res = await importFullLoadout({
        runes: opt.runes
          ? {
              primary_style_id: opt.runes.primary_style,
              sub_style_id: opt.runes.secondary_style,
              selected_perk_ids: [
                ...opt.runes.primary_perks,
                ...opt.runes.secondary_perks,
                ...opt.runes.stat_perks,
              ],
            }
          : null,
        spells: opt.spells.length >= 2 ? [opt.spells[0], opt.spells[1]] : null,
        itemSet: {
          champ_id: selected.champ_id,
          title: `LoL AI Coach · ${selected.name} (${opt.label})`,
          starting_items: opt.starting_items,
          core_items: opt.core_items,
          alternate_items: opt.alternate_items.map((a) => a.item_id),
          potions_optionals: opt.potions_optionals,
          situational_items: opt.situational_items,
        },
        flashKey,
      });
      const ok = [res.runes, res.spells, res.item_set].filter(Boolean);
      if (ok.length > 0) setStatus(`Importado: ${ok.join(" · ")}`);
      if (res.warnings.length > 0) setError(res.warnings.join(" | "));
    } catch (err) {
      setError(String(err));
    } finally {
      setImportingOpt(null);
    }
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
      <div className="panel-header" style={{ marginBottom: 0 }}>
        <div>
          <h1 style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <Trophy size={22} style={{ color: "var(--accent)" }} />
            Tier List y Meta
          </h1>
          <p className="muted" style={{ margin: "4px 0 0" }}>
            Datos reales de KR/EUW Master+, LAN (LA1) y competitivo Pro. Haz clic en un campeón para ver counters, sinergias y sus 3 builds.
          </p>
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {SOURCE_FILTERS.map((sf) => (
            <button
              key={sf.id}
              type="button"
              className={`btn ${source === sf.id ? "btn-primary" : ""}`}
              onClick={() => setSource(sf.id)}
            >
              {sf.label}
            </button>
          ))}
        </div>
      </div>

      <section className="panel" style={{ padding: "12px 16px" }}>
        <div style={{ display: "flex", justifyContent: "space-between", gap: 12, flexWrap: "wrap", alignItems: "center" }}>
          <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
            {ROLE_FILTERS.map((r) => (
              <button
                key={r}
                type="button"
                className={`btn ${role === r ? "btn-primary" : ""}`}
                style={{ padding: "6px 10px", fontSize: 12 }}
                onClick={() => setRole(r)}
              >
                {r === "ALL" ? "Todos" : formatRole(r)}
              </button>
            ))}
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <div style={{ position: "relative" }}>
              <Search size={14} style={{ position: "absolute", left: 10, top: "50%", transform: "translateY(-50%)", color: "var(--fg-muted)" }} />
              <input
                className="input"
                style={{ paddingLeft: 30, width: 180 }}
                placeholder="Buscar campeón..."
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            </div>
            <select
              className="input"
              value={sortKey}
              onChange={(e) => setSortKey(e.target.value as SortKey)}
              aria-label="Ordenar por"
            >
              <option value="score">Ordenar: Tier Score</option>
              <option value="winrate">Ordenar: Winrate</option>
              <option value="pickrate">Ordenar: Pickrate</option>
              <option value="banrate">Ordenar: Banrate</option>
              <option value="games">Ordenar: Partidas</option>
            </select>
          </div>
        </div>
      </section>

      {error && (
        <div className="banner" style={{ marginBottom: 0 }}>
          <span>{error}</span>
        </div>
      )}
      {status && (
        <div className="panel" style={{ padding: "10px 14px", borderColor: "oklch(38% 0.09 152)" }}>
          <span style={{ color: "var(--live)" }}>{status}</span>
        </div>
      )}

      {selected && (
        <section className="panel view-enter">
          <div className="panel-header">
            <div className="champ-cell">
              <ChampionAvatar champion={resolveChampion(championIndex, selected.champ_id, selected.name)} size={48} ring="accent" />
              <div>
                <h3>
                  {selected.name} · {formatRole(selected.role)}
                </h3>
                <span className="subtle mono" style={{ fontSize: 12 }}>
                  Tier {selected.tier} · {selected.winrate}% WR · {selected.games} partidas ({selected.source})
                </span>
              </div>
            </div>
            <button type="button" className="btn" onClick={() => setSelected(null)}>
              Cerrar
            </button>
          </div>

          {detail && (
            <div className="grid-3" style={{ marginBottom: 14 }}>
              <div>
                <span className="stat-label" style={{ display: "flex", alignItems: "center", gap: 4 }}>
                  <TrendingUp size={13} style={{ color: "var(--live)" }} /> Favorable contra
                </span>
                <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 8 }}>
                  {detail.best_matchups.length === 0 ? (
                    <span className="subtle" style={{ fontSize: 12 }}>Sin muestra suficiente</span>
                  ) : (
                    detail.best_matchups.slice(0, 4).map((m) => (
                      <div key={m.champ_id} className="champ-cell" style={{ justifyContent: "space-between" }}>
                        <div className="champ-cell">
                          <ChampionAvatar champion={resolveChampion(championIndex, m.champ_id, m.name)} size={26} />
                          <span style={{ fontSize: 13 }}>{m.name}</span>
                        </div>
                        <span className="mono" style={{ color: "var(--live)", fontSize: 12 }}>
                          {m.winrate}% ({m.games}p)
                        </span>
                      </div>
                    ))
                  )}
                </div>
              </div>

              <div>
                <span className="stat-label" style={{ display: "flex", alignItems: "center", gap: 4 }}>
                  <TrendingDown size={13} style={{ color: "var(--danger)" }} /> Counters difíciles
                </span>
                <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 8 }}>
                  {detail.worst_matchups.length === 0 ? (
                    <span className="subtle" style={{ fontSize: 12 }}>Sin muestra suficiente</span>
                  ) : (
                    detail.worst_matchups.slice(0, 4).map((m) => (
                      <div key={m.champ_id} className="champ-cell" style={{ justifyContent: "space-between" }}>
                        <div className="champ-cell">
                          <ChampionAvatar champion={resolveChampion(championIndex, m.champ_id, m.name)} size={26} ring="danger" />
                          <span style={{ fontSize: 13 }}>{m.name}</span>
                        </div>
                        <span className="mono" style={{ color: "var(--danger)", fontSize: 12 }}>
                          {m.winrate}% ({m.games}p)
                        </span>
                      </div>
                    ))
                  )}
                </div>
              </div>

              <div>
                <span className="stat-label" style={{ display: "flex", alignItems: "center", gap: 4 }}>
                  <Users size={13} style={{ color: "var(--accent)" }} /> Mejores sinergias
                </span>
                <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 8 }}>
                  {detail.best_synergies.length === 0 ? (
                    <span className="subtle" style={{ fontSize: 12 }}>Sin muestra suficiente</span>
                  ) : (
                    detail.best_synergies.slice(0, 4).map((m) => (
                      <div key={m.champ_id} className="champ-cell" style={{ justifyContent: "space-between" }}>
                        <div className="champ-cell">
                          <ChampionAvatar champion={resolveChampion(championIndex, m.champ_id, m.name)} size={26} ring="accent" />
                          <span style={{ fontSize: 13 }}>{m.name}</span>
                        </div>
                        <span className="mono" style={{ color: "var(--accent)", fontSize: 12 }}>
                          {m.winrate}% ({m.games}p)
                        </span>
                      </div>
                    ))
                  )}
                </div>
              </div>
            </div>
          )}

          {build && build.options.length > 0 && (
            <div className="build-options-grid">
              {build.options.map((opt) => (
                <article key={opt.option_index} className="build-option-card">
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <h4>{opt.label}</h4>
                    <span className="mono" style={{ color: "var(--live)", fontSize: 12 }}>
                      {opt.winrate}% WR
                    </span>
                  </div>
                  {opt.runes && (
                    <div className="rune-tree-box">
                      <span className="subtle" style={{ fontSize: 10 }}>
                        {RUNE_TREE_NAMES[opt.runes.primary_style] ?? "Primaria"} +{" "}
                        {RUNE_TREE_NAMES[opt.runes.secondary_style] ?? "Secundaria"}
                      </span>
                      <div className="asset-icons" style={{ marginTop: 4 }}>
                        {opt.runes.primary_perks.slice(0, 1).map((rid) => {
                          const rn = loadoutAssets?.runes[rid];
                          return rn ? (
                            <img key={rid} className="asset-icon rune-icon keystone-icon" src={rn.icon_url} alt={rn.name} title={rn.name} />
                          ) : (
                            <span key={rid} className="asset-chip mono">{rid}</span>
                          );
                        })}
                        {opt.runes.stat_perks.map((sid, idx) => (
                          <span key={`${sid}-${idx}`} className="asset-chip mono" title={describeStatShard(sid).label}>
                            {describeStatShard(sid).short}
                          </span>
                        ))}
                      </div>
                    </div>
                  )}
                  <div className="asset-icons">
                    {opt.core_items.slice(0, 5).map((iid, idx) => {
                      const it = loadoutAssets?.items[iid];
                      return (
                        <img
                          key={`${iid}-${idx}`}
                          className="asset-icon"
                          src={it?.icon_url ?? `https://ddragon.leagueoflegends.com/cdn/${loadoutAssets?.patch ?? "16.24.1"}/img/item/${iid}.png`}
                          alt={it?.name ?? `Item ${iid}`}
                          title={it?.name ?? `Item ${iid}`}
                        />
                      );
                    })}
                  </div>
                  <button
                    type="button"
                    className={`btn ${opt.option_index === 1 ? "btn-primary" : ""}`}
                    disabled={importingOpt === opt.option_index}
                    onClick={() => void handleImport(opt)}
                  >
                    <Download size={13} />
                    {importingOpt === opt.option_index ? "Importando..." : "Importar"}
                  </button>
                </article>
              ))}
            </div>
          )}
        </section>
      )}

      <section className="panel">
        <div className="panel-header">
          <h3>Clasificación ({filtered.length})</h3>
          <span className="subtle mono" style={{ fontSize: 12 }}>
            {loading ? "Cargando..." : `Fuente: ${SOURCE_FILTERS.find((s) => s.id === source)?.label}`}
          </span>
        </div>
        {filtered.length === 0 ? (
          <p className="muted">
            {loading
              ? "Consultando snapshot local..."
              : source === "PRO"
                ? "Aún no hay partidas pro en el snapshot actual. Cuando GitHub Actions publique el siguiente snapshot aparecerán aquí."
                : "Sin datos para este filtro. Descarga o actualiza el snapshot desde Ajustes."}
          </p>
        ) : (
          <table className="table-clean">
            <thead>
              <tr>
                <th>Campeón</th>
                <th>Rol</th>
                <th>Tier</th>
                <th>Score</th>
                <th>Winrate</th>
                <th>Pick%</th>
                <th>Ban%</th>
                <th>Partidas</th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((entry) => {
                const ch = resolveChampion(championIndex, entry.champ_id, entry.name);
                return (
                  <tr key={`${entry.champ_id}-${entry.role}-${entry.source}`}>
                    <td>
                      <div className="champ-cell">
                        <ChampionAvatar champion={ch} fallbackName={entry.name} size={32} />
                        <div>
                          <strong>{ch?.name ?? entry.name}</strong>
                          <div className="subtle mono" style={{ fontSize: 11 }}>{entry.damage_hint}</div>
                        </div>
                      </div>
                    </td>
                    <td className="mono muted">{formatRole(entry.role)}</td>
                    <td>
                      <span className="status-pill mono" style={{ padding: "2px 8px", fontSize: 11, ...tierBadgeStyle(entry.tier) }}>
                        {entry.tier}
                      </span>
                    </td>
                    <td className="mono" style={{ color: "var(--accent)", fontWeight: 600 }}>{entry.score}</td>
                    <td className="mono" style={{ color: entry.winrate >= 51 ? "var(--live)" : entry.winrate < 48 ? "var(--danger)" : undefined }}>
                      {entry.winrate}%
                    </td>
                    <td className="mono muted">{entry.pickrate}%</td>
                    <td className="mono muted">{entry.banrate}%</td>
                    <td className="mono muted">{entry.games}</td>
                    <td>
                      <button type="button" className="btn" style={{ padding: "5px 10px", fontSize: 12 }} onClick={() => void handleInspect(entry)}>
                        Ver detalles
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
