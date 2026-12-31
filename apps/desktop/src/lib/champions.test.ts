import { describe, expect, it } from "vitest";
import {
  buildChampionIndex,
  resolveChampion,
  SPOTLIGHT_CHAMPIONS,
} from "./champions";

describe("champions helper", () => {
  it("indexes and resolves champions by id, key_name, or localized name", () => {
    const idx = buildChampionIndex(SPOTLIGHT_CHAMPIONS);
    expect(resolveChampion(idx, 103)?.name).toBe("Ahri");
    expect(resolveChampion(idx, 0, "jinx")?.champ_id).toBe(222);
    expect(resolveChampion(idx, undefined, "Thresh")?.key_name).toBe("Thresh");
    expect(resolveChampion(idx, 999999, "Unknown")).toBeNull();
  });
});
