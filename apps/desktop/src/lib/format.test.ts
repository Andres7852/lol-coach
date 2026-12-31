import { describe, expect, it } from "vitest";
import { accountBadgeText, formatDuration, formatQueue, formatRole, parseMatchSummary } from "./format";

describe("format helpers", () => {
  it("formats queues, roles, and durations cleanly", () => {
    expect(formatQueue(420)).toBe("SoloQ");
    expect(formatQueue(440)).toBe("Flex");
    expect(formatQueue(999)).toBe("Cola 999");
    expect(formatRole("UTILITY")).toBe("SUPPORT");
    expect(formatRole("BOTTOM")).toBe("ADC");
    expect(formatDuration(185)).toBe("3:05");
  });

  it("handles corrupt summary json without throwing", () => {
    expect(
      parseMatchSummary({
        match_id: "LA1_1",
        queue_id: 420,
        patch: "16.1",
        game_creation: 0,
        duration_sec: 1800,
        summary_json: "{bad json",
        has_timeline: false,
      })
    ).toBeNull();
  });

  it("renders account link badge tones", () => {
    expect(
      accountBadgeText({
        state: "VerifiedLcu",
        puuid: "p1",
        riot_id: "Main#LAN",
        profile_icon_id: 1,
        summoner_level: 100,
      })
    ).toEqual({ label: "LCU · Main#LAN", tone: "live" });

    expect(accountBadgeText({ state: "Unlinked" }).tone).toBe("idle");
  });
});
