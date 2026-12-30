// Prints the notes of a release: its part of CHANGELOG.md, then downloads and installing.
// Fails if the tag is not the version of the app. Run: node scripts/release-notes.mjs v0.2.0
import { readFileSync } from "node:fs";
import { join } from "node:path";

const read = (path) => readFileSync(join(import.meta.dirname, "..", path), "utf8");
const version = read("Cargo.toml").match(/^version = "(.+)"$/m)[1];
const shell = JSON.parse(read("src-tauri/tauri.conf.json")).version;
if (shell !== version) throw new Error(`tauri.conf.json says ${shell}, Cargo.toml says ${version}`);
const tag = process.argv[2];
if (tag !== `v${version}`) throw new Error(`the tag is ${tag}, the version in Cargo.toml is ${version}`);
const part = read("CHANGELOG.md").split(/^## /m).find((p) => p.startsWith(`${version} `));
if (!part) throw new Error(`CHANGELOG.md says nothing about ${version}`);
const changes = part.slice(part.indexOf("\n")).trim().replace(/^### /gm, "## ");
process.stdout.write(read(".github/release-notes.md").replace("{changes}", () => changes).replaceAll("{version}", version));
