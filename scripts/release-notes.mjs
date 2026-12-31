// Prints the notes of a release: what CHANGELOG.md says since the last published one, then downloads and installing.
// Fails if the tag is not the version of the app. Run: node scripts/release-notes.mjs v0.3.0 v0.2.0
// The second tag is the last published release; "none" when there is none yet. Without it, only this version is told.
import { readFileSync } from "node:fs";
import { join } from "node:path";

const read = (path) => readFileSync(join(import.meta.dirname, "..", path), "utf8");
const version = read("Cargo.toml").match(/^version = "(.+)"$/m)[1];
const shell = JSON.parse(read("src-tauri/tauri.conf.json")).version;
if (shell !== version) throw new Error(`tauri.conf.json says ${shell}, Cargo.toml says ${version}`);
const tag = process.argv[2];
if (tag !== `v${version}`) throw new Error(`the tag is ${tag}, the version in Cargo.toml is ${version}`);
const parts = read("CHANGELOG.md").split(/^## /m).slice(1);
if (!parts[0]?.startsWith(`${version} `)) throw new Error(`CHANGELOG.md does not begin with ${version}`);
const last = process.argv[3];
const known = parts.findIndex((p) => p.startsWith(`${last?.slice(1)} `));
const news = last ? parts.slice(0, known < 0 ? parts.length : known) : parts.slice(0, 1);
const text = (part) => part.slice(part.indexOf("\n")).trim();
const changes =
  news.length > 1
    ? news.map((p) => `## ${p.slice(0, p.indexOf(" "))}\n\n${text(p)}`).join("\n\n")
    : text(parts[0]).replace(/^### /gm, "## ");
process.stdout.write(read(".github/release-notes.md").replace("{changes}", () => changes).replaceAll("{version}", version));
