import { expect, test } from "vitest";
import { inline, parse } from "./markdown";

test("times become links, single or in ranges", () => {
  expect(inline("Chốt **ngày 12** [01:22]")).toEqual([
    { t: "text", s: "Chốt " },
    { t: "b", s: "ngày 12" },
    { t: "text", s: " " },
    { t: "time", s: "01:22", at: 82 },
  ]);
  expect(inline("[1:02:03–1:02:10]").map((x) => "at" in x && x.at)).toEqual([3723, 3730]);
  expect(inline("[1] a [x](y)")).toEqual([{ t: "text", s: "[1] a [x](y)" }]);
});

test("nested lists, wrapped lines and tables", () => {
  const b = parse("## A\n- một\n  tiếp\n  - phụ\n- hai\n\n| Việc | Ai |\n|---|---|\n| Gửi | Lan |\n\nHết.");
  expect(b.map((x) => x.t)).toEqual(["h", "list", "table", "p"]);
  const l = b[1];
  if (l.t !== "list") throw new Error();
  expect(l.items).toHaveLength(2);
  expect(l.items[0].children).toHaveLength(1);
});

test("half-written text never hangs", () => {
  const s = "## A\n\n- x\n    - y\n  z\n\n| a | b |\n|--";
  for (let i = 0; i <= s.length; i++) parse(s.slice(0, i));
});
