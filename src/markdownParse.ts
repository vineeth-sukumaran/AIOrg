// Reads the Markdown that AI models write in their answers into a small
// tree the window can draw. Only what answers commonly use is understood:
// headings, lists, tables, code, bold and italic. Everything else stays as text,
// and no HTML in an answer is ever treated as HTML.

export type Inline =
  | { kind: "text"; text: string }
  | { kind: "code"; text: string }
  | { kind: "bold"; parts: Inline[] }
  | { kind: "italic"; parts: Inline[] };

/** One list item: its lines, each already split into inline parts. */
export type Item = { number: number | null; lines: Inline[][] };

export type Block =
  | { kind: "heading"; parts: Inline[] }
  | { kind: "paragraph"; lines: Inline[][] }
  | { kind: "list"; ordered: boolean; items: Item[] }
  | { kind: "table"; head: Inline[][]; rows: Inline[][][] }
  | { kind: "code"; text: string };

/** Splits one line into text, `code`, **bold** and *italic*. */
export function parseInline(text: string): Inline[] {
  const parts: Inline[] = [];
  let plain = "";
  const flush = () => {
    if (plain) parts.push({ kind: "text", text: plain });
    plain = "";
  };

  let i = 0;
  while (i < text.length) {
    const rest = text.slice(i);

    if (rest.startsWith("`")) {
      const end = text.indexOf("`", i + 1);
      if (end > i + 1) {
        flush();
        parts.push({ kind: "code", text: text.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }

    const marker = rest.startsWith("**") ? "**" : rest.startsWith("__") ? "__" : null;
    if (marker) {
      const end = text.indexOf(marker, i + 2);
      if (end > i + 2) {
        flush();
        parts.push({ kind: "bold", parts: parseInline(text.slice(i + 2, end)) });
        i = end + 2;
        continue;
      }
    }

    // A single * is italic only when it hugs a word on both sides, so
    // "2 * 3" and a lone asterisk stay as they are.
    if (rest.startsWith("*") && !rest.startsWith("**") && /\S/.test(text[i + 1] ?? "")) {
      const end = text.indexOf("*", i + 1);
      if (end > i + 1 && /\S/.test(text[end - 1])) {
        flush();
        parts.push({ kind: "italic", parts: parseInline(text.slice(i + 1, end)) });
        i = end + 1;
        continue;
      }
    }

    plain += text[i];
    i += 1;
  }
  flush();
  return parts;
}

const HEADING = /^\s{0,3}#{1,6}\s+(.*)$/;
const BULLET = /^\s{0,3}[-*+]\s+(.*)$/;
const NUMBERED = /^\s{0,3}(\d{1,9})[.)]\s+(.*)$/;
const FENCE = /^\s{0,3}(```|~~~)/;

/** The line under a table's heading row: `|---|:--:|`. */
const TABLE_RULE = /^\s*\|?\s*:?-{1,}:?\s*(\|\s*:?-{1,}:?\s*)*\|?\s*$/;

/** Splits a table row into its cells. A `|` inside `code` or after a
 *  backslash belongs to the cell. */
function cells(line: string): string[] {
  const row = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  const found: string[] = [];
  let cell = "";
  let inCode = false;
  for (let i = 0; i < row.length; i += 1) {
    const c = row[i];
    if (c === "\\" && row[i + 1] === "|") {
      cell += "|";
      i += 1;
    } else if (c === "`") {
      inCode = !inCode;
      cell += c;
    } else if (c === "|" && !inCode) {
      found.push(cell.trim());
      cell = "";
    } else {
      cell += c;
    }
  }
  found.push(cell.trim());
  return found;
}

/** True where a table starts: a row with a `|`, then the rule under it. */
function tableStarts(lines: string[], i: number): boolean {
  return (
    lines[i].includes("|") &&
    i + 1 < lines.length &&
    lines[i + 1].includes("-") &&
    lines[i + 1].includes("|") &&
    TABLE_RULE.test(lines[i + 1])
  );
}

/** Splits an answer into headings, paragraphs, lists, tables and code blocks. */
export function parseMarkdown(source: string): Block[] {
  const blocks: Block[] = [];
  const lines = source.replace(/\r\n?/g, "\n").split("\n");

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];

    if (!line.trim()) {
      i += 1;
      continue;
    }

    if (FENCE.test(line)) {
      const body: string[] = [];
      i += 1;
      while (i < lines.length && !FENCE.test(lines[i])) {
        body.push(lines[i]);
        i += 1;
      }
      i += 1; // the closing fence, if there is one
      blocks.push({ kind: "code", text: body.join("\n") });
      continue;
    }

    const heading = HEADING.exec(line);
    if (heading) {
      blocks.push({ kind: "heading", parts: parseInline(heading[1].replace(/\s+#+\s*$/, "")) });
      i += 1;
      continue;
    }

    if (tableStarts(lines, i)) {
      const head = cells(line).map(parseInline);
      const rows: Inline[][][] = [];
      i += 2;
      while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
        const row = cells(lines[i]).map(parseInline);
        // Every row has as many cells as the heading.
        while (row.length < head.length) row.push([]);
        rows.push(row.slice(0, head.length));
        i += 1;
      }
      blocks.push({ kind: "table", head, rows });
      continue;
    }

    if (BULLET.test(line) || NUMBERED.test(line)) {
      const ordered = NUMBERED.test(line);
      const items: Item[] = [];
      while (i < lines.length) {
        const current = lines[i];
        const numbered = NUMBERED.exec(current);
        const bullet = BULLET.exec(current);
        if (ordered && numbered) {
          items.push({ number: Number(numbered[1]), lines: [parseInline(numbered[2])] });
        } else if (!ordered && bullet) {
          items.push({ number: null, lines: [parseInline(bullet[1])] });
        } else if (current.trim() && /^\s+/.test(current) && items.length > 0) {
          // An indented line continues the item above it.
          items[items.length - 1].lines.push(parseInline(current.trim()));
        } else {
          break;
        }
        i += 1;
      }
      blocks.push({ kind: "list", ordered, items });
      continue;
    }

    const paragraph: Inline[][] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !FENCE.test(lines[i]) &&
      !HEADING.test(lines[i]) &&
      !BULLET.test(lines[i]) &&
      !NUMBERED.test(lines[i]) &&
      !tableStarts(lines, i)
    ) {
      paragraph.push(parseInline(lines[i].trim()));
      i += 1;
    }
    blocks.push({ kind: "paragraph", lines: paragraph });
  }
  return blocks;
}
