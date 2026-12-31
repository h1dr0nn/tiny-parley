// Writes the full licence texts of everything built into the app to src-tauri/resources/third-party.txt.
// Run after changing dependencies: pnpm licenses:write
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dirname, "..");
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, maxBuffer: 1 << 28, encoding: "utf8" });
const text = (dir) =>
  existsSync(dir)
    ? readdirSync(dir)
        .filter((f) => /^(licen[cs]e|copying|notice|unlicense|copyright|ofl)/i.test(f) && !/\.(rs|js|ts|py|toml)$/i.test(f))
        .sort()
        .flatMap((f) => {
          try {
            return [readFileSync(join(dir, f), "utf8").replace(/\r\n/g, "\n").trim()];
          } catch {
            return [];
          }
        })
    : [];

const parts = [];
const add = (name, version, license, dir, url) => parts.push({ name, version, license: license ?? "see text", url, texts: text(dir) });

// Rust: what is reachable from the app without build-time and test dependencies
// on any of the systems there is a release for, wherever this runs
const systems = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin", "aarch64-linux-android"].flatMap((s) => ["--filter-platform", s]);
const meta = JSON.parse(run("cargo", ["metadata", "--format-version", "1", "--locked", ...systems]));
const byId = new Map(meta.packages.map((p) => [p.id, p]));
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
const seen = new Set();
const todo = meta.packages.filter((p) => p.name === "tiny-parley").map((p) => p.id);
while (todo.length) {
  const id = todo.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind == null)) todo.push(d.pkg);
}
const own = new Set(["tiny-parley", "engine"]);
for (const p of [...seen].map((id) => byId.get(id)).sort((a, b) => a.name.localeCompare(b.name)))
  if (!own.has(p.name)) add(p.name, p.version, p.license, dirname(p.manifest_path), p.repository);

// JavaScript, with what each package needs itself
const js = new Set();
const walk = (name, from) => {
  let dir = from;
  while (!existsSync(join(dir, "node_modules", name))) {
    if (dirname(dir) === dir) return;
    dir = dirname(dir);
  }
  const at = realpathSync(join(dir, "node_modules", name));
  if (js.has(at)) return;
  js.add(at);
  const p = JSON.parse(readFileSync(join(at, "package.json"), "utf8"));
  add(p.name, p.version, p.license, at, typeof p.repository === "string" ? p.repository : p.repository?.url);
  for (const d of Object.keys(p.dependencies ?? {})) walk(d, at);
};
for (const d of Object.keys(JSON.parse(readFileSync(join(root, "package.json"), "utf8")).dependencies)) walk(d, root);

// the same text once, with everybody it belongs to; packages without a file refer to the standard text
const texts = new Map();
const bare = [];
for (const p of parts) {
  if (!p.texts.length) bare.push(p);
  for (const t of new Set(p.texts)) texts.set(t, [...(texts.get(t) ?? []), p]);
}
const line = (p) => `${p.name} ${p.version} (${p.license})`;
const out = [
  "Third-party software in Tiny Parley",
  "Models and other data are listed in LICENSES.md.",
  ...(bare.length ? [`Without a licence file of their own; the standard text at https://spdx.org/licenses applies:\n${bare.map((p) => `${line(p)} ${p.url ?? ""}`.trim()).join("\n")}`] : []),
  ...[...texts].map(([t, who]) => `${"=".repeat(80)}\n${who.map(line).join("\n")}\n${"-".repeat(80)}\n${t}`),
];
writeFileSync(join(root, "src-tauri/resources/third-party.txt"), `${out.join("\n\n")}\n`);
console.log(`${parts.length} packages, ${texts.size} texts, ${bare.length} without a file`);
