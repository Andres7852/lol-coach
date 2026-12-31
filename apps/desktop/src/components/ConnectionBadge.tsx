import type { ActiveAccountState } from "../lib/types";
import { accountBadgeText } from "../lib/format";

interface ConnectionBadgeProps {
  accountState: ActiveAccountState;
  gameflowPhase: string;
}

export function ConnectionBadge({ accountState, gameflowPhase }: ConnectionBadgeProps) {
  const badge = accountBadgeText(accountState);
  const lcuOnline = gameflowPhase !== "Offline";
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
      <span className={`status-pill ${badge.tone === "live" ? "live" : badge.tone === "warn" ? "warn" : ""}`}>
        <span className={`dot ${badge.tone === "live" ? "live" : badge.tone === "warn" ? "warn" : ""}`} />
        {badge.label}
      </span>
      <span className={`status-pill mono ${lcuOnline ? "live" : ""}`}>
        <span className={`dot ${lcuOnline ? "live" : ""}`} />
        {lcuOnline ? `Cliente LoL: ${gameflowPhase}` : "Cliente LoL cerrado"}
      </span>
    </div>
  );
}
