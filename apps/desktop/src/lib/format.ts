import type { ActiveAccountState, ParsedMatchInfo, StoredMatchSummary } from "./types";

export const QUEUE_LABELS: Record<number, string> = {
  420: "SoloQ",
  440: "Flex",
  700: "Clash",
  400: "Normal Draft",
  450: "ARAM",
};

export const ROLE_LABELS: Record<string, string> = {
  TOP: "TOP",
  JUNGLE: "JUNGLE",
  MIDDLE: "MIDDLE",
  BOTTOM: "ADC",
  UTILITY: "SUPPORT",
};

export function formatRole(role?: string | null): string {
  if (!role) return "—";
  return ROLE_LABELS[role.toUpperCase()] ?? role.toUpperCase();
}

export function formatQueue(queueId: number): string {
  return QUEUE_LABELS[queueId] ?? `Cola ${queueId}`;
}

export function formatDuration(durationSec: number): string {
  const mins = Math.floor(durationSec / 60);
  const secs = Math.floor(durationSec % 60);
  return `${mins}:${secs.toString().padStart(2, "0")}`;
}

export function parseMatchSummary(row: StoredMatchSummary): ParsedMatchInfo | null {
  try {
    return JSON.parse(row.summary_json) as ParsedMatchInfo;
  } catch {
    return null;
  }
}

export function accountBadgeText(state: ActiveAccountState): {
  label: string;
  tone: "live" | "warn" | "idle";
} {
  switch (state.state) {
    case "VerifiedLcu":
      return { label: `LCU · ${state.riot_id}`, tone: "live" };
    case "LinkedRiotId":
      return { label: `Riot ID · ${state.riot_id}`, tone: "idle" };
    case "Mismatch":
      return {
        label: `Otra cuenta en LoL (${state.lcu.game_name}#${state.lcu.tag_line})`,
        tone: "warn",
      };
    case "Unlinked":
      return { label: "Sin cuenta vinculada", tone: "idle" };
  }
}
