import { describe, expect, it } from "vitest";
import { parseInlineTokens, parseMarkdownBlocks } from "./markdown";

describe("markdown parser", () => {
  it("parses headings, bullets, ordered lists, quotes, and paragraphs", () => {
    const md = [
      "### Veredicto de Draft",
      "Juega **Ahri** contra Orianna.",
      "",
      "### Top Picks",
      "- **Ahri**: 62% score",
      "- **Syndra**: buen control",
      "",
      "1. Prioriza push temprano",
      "2. Asegura río",
      "",
      "> Mantén ward en raptor.",
    ].join("\n");

    const blocks = parseMarkdownBlocks(md);
    expect(blocks.map((b) => b.type)).toEqual([
      "heading",
      "paragraph",
      "heading",
      "bullet",
      "ordered",
      "quote",
    ]);
  });

  it("tokenizes bold and inline code without raw html", () => {
    const tokens = parseInlineTokens("Pick **Lee Sin** con `6692` en early.");
    expect(tokens).toEqual([
      { type: "text", value: "Pick " },
      { type: "bold", value: "Lee Sin" },
      { type: "text", value: " con " },
      { type: "code", value: "6692" },
      { type: "text", value: " en early." },
    ]);
  });
});
