/** The part of Markdown that summaries use, as a tree the page can draw. */
export type Inline = { t: "text" | "b" | "i" | "code"; s: string } | { t: "time"; s: string; at: number };
export interface ListItem {
  text: Inline[];
  children: Block[];
}
export type Block =
  | { t: "h"; level: number; text: Inline[] }
  | { t: "p"; text: Inline[] }
  | { t: "list"; ordered: boolean; items: ListItem[] }
  | { t: "table"; head: Inline[][]; rows: Inline[][][] };

const seconds = (s: string) => s.split(":").reduce((a, n) => a * 60 + Number(n), 0);

export function inline(s: string): Inline[] {
  const out: Inline[] = [];
  const re = /\*\*(.+?)\*\*|__(.+?)__|\*(?!\s)(.+?)\*|`([^`]+)`|\[((?:\d+:)?\d{1,3}:\d{2}(?:\s*[-–,;]\s*(?:\d+:)?\d{1,3}:\d{2})*)\]/g;
  let from = 0;
  for (const m of s.matchAll(re)) {
    if (m.index > from) out.push({ t: "text", s: s.slice(from, m.index) });
    if (m[5]) for (const x of m[5].split(/\s*[-–,;]\s*/)) out.push({ t: "time", s: x, at: seconds(x) });
    else if (m[4]) out.push({ t: "code", s: m[4] });
    else if (m[3]) out.push({ t: "i", s: m[3] });
    else out.push({ t: "b", s: m[1] ?? m[2] });
    from = m.index + m[0].length;
  }
  if (from < s.length) out.push({ t: "text", s: s.slice(from) });
  return out;
}

const cells = (l: string) => l.trim().replace(/^\||\|$/g, "").split("|").map((c) => inline(c.trim()));
const bullet = /^(\s*)([-*+•]|\d+[.)])\s+(.*)$/;

export function parse(md: string): Block[] {
  const lines = md.replace(/\r/g, "").split("\n");
  const out: Block[] = [];
  let i = 0;
  const list = (indent: number): Block => {
    const items: ListItem[] = [];
    const ordered = /\d/.test(bullet.exec(lines[i])?.[2] ?? "");
    while (i < lines.length) {
      const m = bullet.exec(lines[i]);
      if (!m) {
        // a wrapped line belongs to the item above it
        if (lines[i].trim() && /^\s/.test(lines[i]) && items.length) items[items.length - 1].text.push(...inline(` ${lines[i++].trim()}`));
        else if (!lines[i].trim() && bullet.test(lines[i + 1] ?? "")) i++;
        else break;
      } else if (m[1].length > indent + 1 && items.length) items[items.length - 1].children.push(list(m[1].length));
      else if (m[1].length < indent) break;
      else {
        items.push({ text: inline(m[3]), children: [] });
        i++;
      }
    }
    return { t: "list", ordered, items };
  };
  while (i < lines.length) {
    const l = lines[i];
    const h = /^(#{1,6})\s+(.*)$/.exec(l);
    if (!l.trim() || /^\s*([-*_])\1{2,}\s*$/.test(l)) i++;
    else if (h) {
      out.push({ t: "h", level: h[1].length, text: inline(h[2]) });
      i++;
    } else if (bullet.test(l)) out.push(list(/^\s*/.exec(l)?.[0].length ?? 0));
    else if (l.trim().startsWith("|") && /^[\s|:-]+$/.test(lines[i + 1] ?? "") && lines[i + 1]?.includes("-")) {
      const head = cells(l);
      const rows: Inline[][][] = [];
      for (i += 2; lines[i]?.trim().startsWith("|"); i++) rows.push(cells(lines[i]));
      out.push({ t: "table", head, rows });
    } else {
      const text: string[] = [];
      while (i < lines.length && lines[i].trim() && !/^#{1,6}\s/.test(lines[i]) && !bullet.test(lines[i])) text.push(lines[i++].trim());
      out.push({ t: "p", text: inline(text.join(" ")) });
    }
  }
  return out;
}
