import { describe, expect, it } from "vitest";
import { describeStatShard, RUNE_TREE_NAMES } from "./runes";

describe("runes helpers", () => {
  it("maps known stat shards and falls back cleanly for unknown ids", () => {
    expect(describeStatShard(5008).short).toBe("AF");
    expect(describeStatShard(5001).label).toContain("Vida");
    expect(describeStatShard(9999)).toEqual({
      id: 9999,
      label: "Fragmento 9999",
      short: "9999",
    });
  });

  it("exposes localized rune tree names", () => {
    expect(RUNE_TREE_NAMES[8000]).toBe("Precisión");
    expect(RUNE_TREE_NAMES[8400]).toBe("Valor");
  });
});
