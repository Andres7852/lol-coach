import type { ChampionCatalogEntry } from "./types";

export interface ChampionIndex {
  byId: Map<number, ChampionCatalogEntry>;
  byKey: Map<string, ChampionCatalogEntry>;
}

export function buildChampionIndex(entries: ChampionCatalogEntry[]): ChampionIndex {
  const byId = new Map<number, ChampionCatalogEntry>();
  const byKey = new Map<string, ChampionCatalogEntry>();
  for (const entry of entries) {
    byId.set(entry.champ_id, entry);
    byKey.set(entry.key_name.toLowerCase(), entry);
    byKey.set(entry.name.toLowerCase(), entry);
  }
  return { byId, byKey };
}

export function resolveChampion(
  index: ChampionIndex,
  champId?: number | null,
  keyOrName?: string | null
): ChampionCatalogEntry | null {
  if (champId && champId > 0) {
    const found = index.byId.get(champId);
    if (found) return found;
  }
  if (keyOrName) {
    const found = index.byKey.get(keyOrName.trim().toLowerCase());
    if (found) return found;
  }
  return null;
}

export function damageAccent(hint?: string): string {
  switch (hint) {
    case "AP":
      return "var(--ap)";
    case "HYBRID":
      return "var(--accent)";
    default:
      return "var(--ad)";
  }
}

export const SPOTLIGHT_CHAMPIONS: ChampionCatalogEntry[] = [
  {
    champ_id: 103,
    key_name: "Ahri",
    name: "Ahri",
    title: "la Vastaya de Nueve Colas",
    damage_hint: "AP",
    icon_url: "https://ddragon.leagueoflegends.com/cdn/15.24.1/img/champion/Ahri.png",
    splash_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Ahri_0.jpg",
    loading_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/loading/Ahri_0.jpg",
  },
  {
    champ_id: 222,
    key_name: "Jinx",
    name: "Jinx",
    title: "la Bala Perdida",
    damage_hint: "AD",
    icon_url: "https://ddragon.leagueoflegends.com/cdn/15.24.1/img/champion/Jinx.png",
    splash_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Jinx_0.jpg",
    loading_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/loading/Jinx_0.jpg",
  },
  {
    champ_id: 157,
    key_name: "Yasuo",
    name: "Yasuo",
    title: "el Imperdonable",
    damage_hint: "AD",
    icon_url: "https://ddragon.leagueoflegends.com/cdn/15.24.1/img/champion/Yasuo.png",
    splash_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Yasuo_0.jpg",
    loading_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/loading/Yasuo_0.jpg",
  },
  {
    champ_id: 412,
    key_name: "Thresh",
    name: "Thresh",
    title: "el Carcelero Implacable",
    damage_hint: "AP",
    icon_url: "https://ddragon.leagueoflegends.com/cdn/15.24.1/img/champion/Thresh.png",
    splash_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/splash/Thresh_0.jpg",
    loading_url: "https://ddragon.leagueoflegends.com/cdn/img/champion/loading/Thresh_0.jpg",
  },
];
