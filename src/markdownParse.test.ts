import { describe, expect, it } from "vitest";

import { parseInline, parseMarkdown } from "./markdownParse";

const text = (t: string) => ({ kind: "text", text: t });

describe("parseInline", () => {
  it("finds code, bold and italic", () => {
    expect(parseInline("Run `list` and **stop** *now*.")).toEqual([
      text("Run "),
      { kind: "code", text: "list" },
      text(" and "),
      { kind: "bold", parts: [text("stop")] },
      text(" "),
      { kind: "italic", parts: [text("now")] },
      text("."),
    ]);
  });

  it("leaves lone markers and arithmetic alone", () => {
    expect(parseInline("2 * 3 = 6 and a ` tick")).toEqual([text("2 * 3 = 6 and a ` tick")]);
    expect(parseInline("**unclosed")).toEqual([text("**unclosed")]);
  });

  it("keeps markers inside code as they are", () => {
    expect(parseInline("`1. [ ] **Buy** milk`")).toEqual([
      { kind: "code", text: "1. [ ] **Buy** milk" },
    ]);
  });

  it("treats HTML as plain text", () => {
    expect(parseInline("<img src=x onerror=alert(1)>")).toEqual([
      text("<img src=x onerror=alert(1)>"),
    ]);
  });
});

describe("parseMarkdown", () => {
  it("reads an answer as a real product owner wrote it", () => {
    // From a test run with Antigravity.
    const answer = [
      "Great, here is the plan:",
      "",
      "### Build order & features",
      "1. **Add and save:** `add \"<task>\"` saves a new task.",
      "2. In a new terminal, `list` shows:",
      "   `1. [ ] Buy milk`",
      "",
      "### Assumptions",
      "Unless you have a preference:",
      "- Where the file is stored.",
      "- What `list` shows when empty.",
      "",
      "If that looks right, we're ready.",
    ].join("\n");

    const blocks = parseMarkdown(answer);
    expect(blocks.map((b) => b.kind)).toEqual([
      "paragraph",
      "heading",
      "list",
      "heading",
      "paragraph",
      "list",
      "paragraph",
    ]);

    const numbered = blocks[2];
    if (numbered.kind !== "list") throw new Error("expected a list");
    expect(numbered.ordered).toBe(true);
    expect(numbered.items.map((item) => item.number)).toEqual([1, 2]);
    // The indented line belongs to the second item.
    expect(numbered.items[1].lines).toHaveLength(2);
    expect(numbered.items[1].lines[1]).toEqual([{ kind: "code", text: "1. [ ] Buy milk" }]);

    const bullets = blocks[5];
    if (bullets.kind !== "list") throw new Error("expected a list");
    expect(bullets.ordered).toBe(false);
    expect(bullets.items).toHaveLength(2);
  });

  it("keeps a list's own numbers", () => {
    const blocks = parseMarkdown("3. third\n4. fourth");
    if (blocks[0].kind !== "list") throw new Error("expected a list");
    expect(blocks[0].items.map((item) => item.number)).toEqual([3, 4]);
  });

  it("reads fenced code without touching what is inside", () => {
    const blocks = parseMarkdown("Try:\n```sh\ntodo add \"x\"\n# not a heading\n```\nDone.");
    expect(blocks).toEqual([
      { kind: "paragraph", lines: [[text("Try:")]] },
      { kind: "code", text: 'todo add "x"\n# not a heading' },
      { kind: "paragraph", lines: [[text("Done.")]] },
    ]);
  });

  it("keeps line breaks inside a paragraph and survives odd input", () => {
    expect(parseMarkdown("one\ntwo\r\n\r\nthree")).toEqual([
      { kind: "paragraph", lines: [[text("one")], [text("two")]] },
      { kind: "paragraph", lines: [[text("three")]] },
    ]);
    expect(parseMarkdown("")).toEqual([]);
    expect(parseMarkdown("```\nnever closed")).toEqual([{ kind: "code", text: "never closed" }]);
  });

  it("reads a table, with code that holds a bar", () => {
    const blocks = parseMarkdown(
      [
        "These examples show it:",
        "| Command | Expected result |",
        "|---|:--|",
        '| `py todo.py add "Buy milk"` | Prints **Added 1**. |',
        "| `a | b` | one cell short",
        "",
        "After the table.",
      ].join("\n"),
    );
    expect(blocks.map((b) => b.kind)).toEqual(["paragraph", "table", "paragraph"]);
    const table = blocks[1];
    if (table.kind !== "table") throw new Error("not a table");
    expect(table.head).toEqual([[text("Command")], [text("Expected result")]]);
    expect(table.rows[0]).toEqual([
      [{ kind: "code", text: 'py todo.py add "Buy milk"' }],
      [text("Prints "), { kind: "bold", parts: [text("Added 1")] }, text(".")],
    ]);
    expect(table.rows[1]).toEqual([[{ kind: "code", text: "a | b" }], [text("one cell short")]]);
  });

  it("does not take a line with a bar for a table", () => {
    expect(parseMarkdown("Use a | b here\nand --- there").map((b) => b.kind)).toEqual([
      "paragraph",
    ]);
  });
});
