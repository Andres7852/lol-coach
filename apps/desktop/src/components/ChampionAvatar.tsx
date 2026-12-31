import { useState } from "react";
import type { ChampionCatalogEntry } from "../lib/types";

interface ChampionAvatarProps {
  champion: ChampionCatalogEntry | null;
  fallbackName?: string;
  size?: number;
  ring?: "accent" | "live" | "danger" | "none";
}

export function ChampionAvatar({
  champion,
  fallbackName,
  size = 38,
  ring = "none",
}: ChampionAvatarProps) {
  const [failed, setFailed] = useState(false);
  const label = champion?.name ?? fallbackName ?? "?";
  const initials = label.slice(0, 2).toUpperCase();

  return (
    <div
      className={`champ-avatar ${ring !== "none" ? `ring-${ring}` : ""}`}
      style={{ width: size, height: size }}
      title={champion ? `${champion.name} — ${champion.title}` : label}
    >
      {champion && !failed ? (
        <img
          src={champion.icon_url}
          alt={label}
          loading="lazy"
          onError={() => setFailed(true)}
        />
      ) : (
        <span className="champ-avatar-fallback">{initials}</span>
      )}
    </div>
  );
}
