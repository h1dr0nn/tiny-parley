// every operation on a finished recording, checked against what is on disk
import fs from "node:fs";
import { app } from "./lib.mjs";
const { p, errors, shot } = await app();
const inv = (c, a) => p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a).catch((e) => "ERR " + e), [c, a]);
const ok = (n, v) => console.log(v ? "ok  " : "FAIL", n);
const S = `${process.env.CLIPS}/`;
const f = (n, mic) => ({ type: "file", path: S + n.replace("data/", ""), mic });
const root = `${process.env.REC}/`;
await p.waitForSelector(".sidebar"); await p.waitForTimeout(600); await shot("f0");
ok("English by default", (await inv("state")).lang === "en");
const r = await inv("start", { options: { kind: "translate", title: "", lang: null, terms: [], sources: [f("data/conv_mic.wav", true), f("data/conv_rem.wav", false)] } });
await p.reload(); await p.click(".entry >> nth=0"); await p.waitForSelector(".live-bar"); await p.waitForTimeout(40000); await shot("f1");
await p.click(".stop"); await p.waitForSelector(".player", { timeout: 40000 });
let m = await inv("get", { id: r.id }); ok("segments", m.segments.length >= 5); ok("no problem noted", !m.problem);
ok("translated", m.segments.every((s) => s.translation)); ok("languages", new Set(m.segments.map((s) => s.lang)).size === 2);
await p.click(".segmented button >> nth=1"); await p.waitForTimeout(400); await shot("f2");
// edit text in the interface
await p.hover(".line >> nth=0"); await p.click(".line >> nth=0 >> [aria-label=Edit]"); await p.fill("textarea >> nth=0", "Edited sentence."); await shot("f3"); await p.click("button:has-text('Save')"); await p.waitForTimeout(500);
m = await inv("get", { id: r.id }); ok("edit saved", m.segments.some((s) => s.text === "Edited sentence."));
// rename, then merge
await p.click(".chip >> nth=0"); await p.fill(".popover input", "Lan"); await p.keyboard.press("Enter"); await p.waitForTimeout(500);
m = await inv("get", { id: r.id }); ok("renamed", m.speakers.some((s) => s.name === "Lan")); const n = m.speakers.length;
await p.keyboard.press("Escape"); await p.click(".chip >> nth=1"); await p.waitForTimeout(200); await p.click(".popover .menu button >> nth=0"); await p.waitForTimeout(600);
m = await inv("get", { id: r.id }); ok(`merged ${n} to ${m.speakers.length}`, m.speakers.length === n - 1);
await p.keyboard.press("Escape");
await inv("set_title", { id: r.id, title: "Test: a/b?" }); await p.waitForTimeout(300);
const dir = root + fs.readdirSync(root).find((x) => x.includes("Test")); ok("folder renamed " + dir.slice(root.length), fs.existsSync(dir));
for (const [w, e] of [["transcript", "docx"], ["transcript", "md"], ["transcript", "txt"], ["transcript", "srt"], ["audio", "m4a"]]) {
  const to = `${process.env.REC}/../out-test.${e}`; const x = await inv("export", { id: r.id, what: w, path: to });
  ok(`export ${e} ${x ?? ""}`, fs.existsSync(to) && fs.statSync(to).size > 200); if (e === "srt") console.log(fs.readFileSync(to, "utf8").slice(0, 160)); fs.rmSync(to, { force: true });
}
await p.reload(); await p.waitForSelector(".entry"); await p.click(".entry >> nth=0"); await p.click("[aria-label='More'], .tools button"); await p.click("text=Move to Trash"); await p.waitForTimeout(300); await p.click(".alert button >> nth=0"); await p.waitForTimeout(1500);
ok("trashed", !fs.existsSync(dir) && (await inv("list", { query: "" })).length === 0); await shot("f4");
console.log(errors); process.exit(0);
