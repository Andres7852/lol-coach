import { useEffect, useState, type PointerEvent } from "react";
import { ChevronLeft, ChevronRight, Award, Sparkles } from "lucide-react";
import type { ChampionCatalogEntry, MasteryRecord } from "../lib/types";
import { ChampionAvatar } from "./ChampionAvatar";

interface ShowcaseItem {
  champion: ChampionCatalogEntry;
  masteryLevel?: number;
  masteryPoints?: number;
  rankLabel?: string;
}

interface ChampionShowcase3DProps {
  items: ShowcaseItem[];
  subtitle: string;
  onActionClick?: () => void;
  actionLabel?: string;
}

export function ChampionShowcase3D({
  items,
  subtitle,
  onActionClick,
  actionLabel,
}: ChampionShowcase3DProps) {
  const [activeIdx, setActiveIdx] = useState(0);
  const [tilt, setTilt] = useState({ rx: 0, ry: 0, gx: 50, gy: 40, hovering: false });
  const [imgFailed, setImgFailed] = useState(false);

  const safeLen = items.length;
  const current = items[safeLen > 0 ? activeIdx % safeLen : 0];

  useEffect(() => {
    setImgFailed(false);
  }, [current?.champion.champ_id]);

  // Smooth auto-rotation through featured champions while user is not hovering.
  useEffect(() => {
    if (safeLen <= 1 || tilt.hovering) return;
    const timer = window.setInterval(() => {
      setActiveIdx((prev) => (prev + 1) % safeLen);
    }, 5200);
    return () => window.clearInterval(timer);
  }, [safeLen, tilt.hovering]);

  if (!current) return null;

  function handlePointerMove(e: PointerEvent<HTMLDivElement>) {
    const rect = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - rect.left) / rect.width;
    const py = (e.clientY - rect.top) / rect.height;
    setTilt({
      rx: (0.5 - py) * 18,
      ry: (px - 0.5) * 24,
      gx: px * 100,
      gy: py * 100,
      hovering: true,
    });
  }

  function handlePointerLeave() {
    setTilt({ rx: 0, ry: 0, gx: 50, gy: 40, hovering: false });
  }

  const goPrev = () => setActiveIdx((prev) => (prev - 1 + safeLen) % safeLen);
  const goNext = () => setActiveIdx((prev) => (prev + 1) % safeLen);

  return (
    <section
      className="showcase-hero"
      aria-label="Vitrina 3D de campeón"
      onPointerMove={handlePointerMove}
      onPointerLeave={handlePointerLeave}
    >
      {/* Blurred splash backdrop */}
      <div
        key={`bg-${current.champion.champ_id}`}
        className="showcase-backdrop"
        style={{
          backgroundImage: `url(${current.champion.splash_url})`,
        }}
      />
      <div className="showcase-vignette" />
      <div className="showcase-grid-lines" />

      <div className="showcase-layout">
        {/* Left copy / telemetry */}
        <div className="showcase-info">
          <div className="showcase-eyebrow">
            <Sparkles size={13} />
            <span>{subtitle}</span>
          </div>

          <div key={`txt-${current.champion.champ_id}`} className="showcase-text-swap">
            <h1 className="showcase-title">{current.champion.name}</h1>
            <p className="showcase-champ-sub">{current.champion.title}</p>
          </div>

          <div className="showcase-meta-row">
            <span className="showcase-chip mono">
              {current.champion.damage_hint}
            </span>
            {current.masteryLevel != null && (
              <span className="showcase-chip mono chip-amber">
                <Award size={12} />
                Maestría {current.masteryLevel}
              </span>
            )}
            {current.masteryPoints != null && (
              <span className="showcase-chip mono">
                {current.masteryPoints.toLocaleString("es-MX")} pts
              </span>
            )}
            {current.rankLabel && (
              <span className="showcase-chip mono chip-live">{current.rankLabel}</span>
            )}
          </div>

          <div className="showcase-controls">
            {onActionClick && actionLabel && (
              <button type="button" className="btn btn-primary btn-glow" onClick={onActionClick}>
                {actionLabel}
              </button>
            )}
            {safeLen > 1 && (
              <div className="showcase-arrows">
                <button
                  type="button"
                  className="icon-btn"
                  onClick={goPrev}
                  aria-label="Campeón anterior"
                >
                  <ChevronLeft size={16} />
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  onClick={goNext}
                  aria-label="Siguiente campeón"
                >
                  <ChevronRight size={16} />
                </button>
              </div>
            )}
          </div>

          {safeLen > 1 && (
            <div className="showcase-thumbs" role="tablist" aria-label="Seleccionar campeón">
              {items.map((item, idx) => (
                <button
                  key={item.champion.champ_id}
                  type="button"
                  role="tab"
                  aria-selected={idx === activeIdx}
                  className={`showcase-thumb ${idx === activeIdx ? "active" : ""}`}
                  onClick={() => setActiveIdx(idx)}
                  title={item.champion.name}
                >
                  <ChampionAvatar
                    champion={item.champion}
                    size={36}
                    ring={idx === activeIdx ? "accent" : "none"}
                  />
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Right 3D rotating showcase object */}
        <div className="showcase-stage">
          <div
            className={`showcase-turntable ${tilt.hovering ? "is-tilting" : ""}`}
            style={{
              transform: tilt.hovering
                ? `rotateX(${tilt.rx}deg) rotateY(${tilt.ry}deg)`
                : undefined,
            }}
          >
            {/* Outer counter-rotating orbital ring */}
            <svg className="orbit-ring orbit-outer" viewBox="0 0 320 320" aria-hidden="true">
              <circle
                cx="160"
                cy="160"
                r="148"
                fill="none"
                stroke="currentColor"
                strokeWidth="1"
                strokeDasharray="6 10"
                opacity="0.38"
              />
              <path
                d="M 160 12 A 148 148 0 0 1 298 110"
                fill="none"
                stroke="var(--accent)"
                strokeWidth="2.5"
                strokeLinecap="round"
              />
              <path
                d="M 160 308 A 148 148 0 0 1 22 210"
                fill="none"
                stroke="var(--live)"
                strokeWidth="2"
                strokeLinecap="round"
                opacity="0.7"
              />
            </svg>

            {/* Inner astrolabe ring */}
            <svg className="orbit-ring orbit-inner" viewBox="0 0 280 280" aria-hidden="true">
              <circle
                cx="140"
                cy="140"
                r="128"
                fill="none"
                stroke="var(--accent)"
                strokeWidth="1"
                strokeDasharray="2 14"
                opacity="0.55"
              />
            </svg>

            {/* Floating 3D Champion Medallion Card */}
            <div key={`card-${current.champion.champ_id}`} className="showcase-card-3d">
              {!imgFailed ? (
                <img
                  src={current.champion.loading_url}
                  alt={current.champion.name}
                  className="showcase-card-img"
                  onError={() => setImgFailed(true)}
                />
              ) : (
                <div className="showcase-card-fallback">
                  <ChampionAvatar champion={current.champion} size={96} ring="accent" />
                </div>
              )}
              <div
                className="showcase-sheen"
                style={{
                  background: `radial-gradient(circle at ${tilt.gx}% ${tilt.gy}%, oklch(98% 0.04 82 / 0.28), transparent 58%)`,
                }}
              />
              <div className="showcase-card-frame" />
              <div className="showcase-card-badge">
                <ChampionAvatar champion={current.champion} size={40} ring="accent" />
                <div>
                  <strong>{current.champion.name}</strong>
                  <span className="mono">{current.champion.damage_hint}</span>
                </div>
              </div>
            </div>

            {/* Ground specular shadow */}
            <div className="showcase-floor-glow" />
          </div>
        </div>
      </div>
    </section>
  );
}

export function buildShowcaseItems(
  masteries: MasteryRecord[],
  resolveChamp: (id: number) => ChampionCatalogEntry | null,
  spotlight: ChampionCatalogEntry[],
  rankLabel?: string
): ShowcaseItem[] {
  const fromMastery: ShowcaseItem[] = [];
  for (const m of masteries.slice(0, 5)) {
    const ch = resolveChamp(m.champ_id);
    if (ch) {
      fromMastery.push({
        champion: ch,
        masteryLevel: m.mastery_level,
        masteryPoints: m.mastery_points,
        rankLabel,
      });
    }
  }
  if (fromMastery.length > 0) return fromMastery;
  return spotlight.map((ch) => ({ champion: ch, rankLabel }));
}
