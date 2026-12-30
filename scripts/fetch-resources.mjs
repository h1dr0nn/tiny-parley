// Fetches what the app bundles: speech and speaker models, and llama.cpp for this system.
// Every file is pinned to a revision; files already here and intact are kept. Run: pnpm resources
// For the phone version, on any system: pnpm resources --android
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { gunzipSync } from "node:zlib";

const android = process.argv.includes("--android");
const mac = process.platform === "darwin" && !android;
const root = join(import.meta.dirname, "../src-tauri/resources");
const ASR = "https://raw.githubusercontent.com/dkaraush/tinyasr/c2e03f26442ab2e4b9e14c3919a85eede2f86d84/models";
const SPEAKERS = "https://huggingface.co/avencera/speakrs-models/resolve/67f963b6a1d94fcd4678948237b3cc8bd69bf1d8";
const LLAMA = "b13815";

const files = {
  "en-ru-uk.tzf": "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
  "vi.tzf": "6c4f2ad58ad6444bae8c636c98d0ed6ef8305f266bac5769d948dcb366ade31f",
  "silero_vad.onnx": "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
  "tinylid.bin": "fd4535843d26625a3267b5ca269e145007c62188da718672930bb409653e64bc",
  "speakrs/plda_lda.npy": "e20c9b012bebd1aabda5a38a127e63a43cf35debdc502715fc143e2fb6bc3c4b",
  "speakrs/plda_mean1.npy": "e424c0c352182aa8e0f555dec1f3b30e29a20b9ed6b25d339f112af92e51e36f",
  "speakrs/plda_mean2.npy": "6f6fb708a2037197b5b84ffeaa8f140cb878088fbecd6ab042ad26a7691bd2cf",
  "speakrs/plda_mu.npy": "d286d48acf99bbc1ed1502fed0a3e361ae5626ce1870c8be9f7397c5e47886c6",
  "speakrs/plda_phi.npy": "1f403ada4969a5897b24912e5c25b81ed446b3a513a90135bef3c5c885992677",
  "speakrs/plda_psi.npy": "d7128c9ed2f28a9781971805131129f077c04f948e2df12e52dcdb99f2b4e5f5",
  "speakrs/plda_tr.npy": "e700b68cb319de3fafb5fa093eb9222c23c447084741f8d3a533640d425510ee",
  "speakrs/segmentation-3.0.safetensors": "88e7883cf56f679170e162419efddf970f929915281ebce80e351c42b5a7115d",
  "speakrs/wespeaker-multimask-tail.safetensors": "b97b090ceebcf10924732ad4552a2d867d76d38dcc1409a13687a6ba71ff1ef3",
  "speakrs/wespeaker-voxceleb-resnet34.min_num_samples.txt": "e4df891c484d7abb985dadf539fa1883a646dab6337af5cae4159c587b7050cc",
};

// Core ML versions of the speaker models
const bundles = [
  "segmentation-3.0", "segmentation-3.0-b32", "segmentation-3.0-b64",
  "wespeaker-fbank", "wespeaker-fbank-b32", "wespeaker-fbank-30s", "wespeaker-multimask-tail-b32",
  "wespeaker-voxceleb-resnet34-tail", "wespeaker-voxceleb-resnet34-tail-b3", "wespeaker-voxceleb-resnet34-tail-b32",
  ...[21, 36, 51, 81, 111].map((w) => `wespeaker-chunk-emb-p1s-w${w}`),
];

const llama = android
  ? ["android-arm64.tar.gz", "28fba2ec32917a34f7009fa71eb51911a68c6c015415412fe53030f0f6562c22"]
  : mac
  ? ["macos-arm64.tar.gz", "85c001c5f5dd957c597183fc436972e905a36fdd80bf6c7cf28655ac91af54c0"]
  : ["win-vulkan-x64.zip", "c030a95651ca5daf5d8a56636f00d94f67fc97779bd26741fb53b320a956a07b"];

const sha = (b) => createHash("sha256").update(b).digest("hex");

async function get(url, sum) {
  for (let n = 1; ; n++) {
    try {
      const r = await fetch(url);
      if (!r.ok) throw new Error(`${r.status} ${url}`);
      const b = Buffer.from(await r.arrayBuffer());
      if (sum && sha(b) !== sum) throw new Error(`checksum mismatch: ${url}`);
      return b;
    } catch (e) {
      if (n === 4) throw e;
      await new Promise((r) => setTimeout(r, 2000 * n));
    }
  }
}

function put(path, data) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, data);
}

for (const [name, sum] of Object.entries(files)) {
  const path = join(root, "models", name);
  if (existsSync(path) && sha(readFileSync(path)) === sum) continue;
  console.log(name);
  const speaker = name.startsWith("speakrs/");
  const b = speaker ? await get(`${SPEAKERS}/${name.slice(8)}`) : gunzipSync(await get(`${ASR}/${name}.gz`));
  if (sha(b) !== sum) throw new Error(`checksum mismatch: ${name}`);
  put(path, b);
}

if (mac) {
  for (const b of bundles) {
    for (const f of ["model.mil", "coremldata.bin", "weights/weight.bin", "analytics/coremldata.bin"]) {
      const name = `${b}.mlmodelc/${f}`;
      const path = join(root, "models/speakrs", name);
      if (existsSync(path)) continue;
      console.log(name);
      put(path, await get(`${SPEAKERS}/${name}`));
    }
  }
}

// a phone runs programs only from the libraries of the app package
const out = android ? join(root, "../gen/android/app/src/main/jniLibs/arm64-v8a") : join(root, "llama");
const stamp = join(out, "version.txt");
if (!existsSync(stamp) || readFileSync(stamp, "utf8") !== LLAMA) {
  console.log(`llama.cpp ${LLAMA}`);
  const tmp = mkdtempSync(join(tmpdir(), "llama-"));
  const zip = join(tmp, "a");
  writeFileSync(zip, await get(`https://github.com/ggml-org/llama.cpp/releases/download/${LLAMA}/llama-${LLAMA}-bin-${llama[0]}`, llama[1]));
  mkdirSync(join(tmp, "x"));
  // bsdtar, part of both systems, reads zip and tar.gz
  const tar = process.platform !== "win32" ? "tar" : join(process.env.SystemRoot, "System32/tar.exe");
  execFileSync(tar, ["-xf", zip, "-C", join(tmp, "x")]);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  const all = readdirSync(join(tmp, "x"), { recursive: true, withFileTypes: true }).filter((f) => !f.isDirectory());
  const wanted = android
    ? /^(llama-server|lib(llama-server-impl|llama-common|llama|mtmd|ggml|ggml-base|ggml-cpu-.*)\.so)$/
    : mac
    ? /^(llama-server|lib(llama|ggml|mtmd).*\.dylib|.*\.metal(lib)?|LICENSE.*)$/
    : /^(llama-server\.exe|(llama-server-impl|llama-common|llama|mtmd|ggml|ggml-base|ggml-vulkan|ggml-cpu-.*|libomp)\.dll|LICENSE.*)$/;
  for (const f of all) {
    if (wanted.test(f.name)) cpSync(join(f.parentPath, f.name), join(out, android && f.name === "llama-server" ? "libllama-server.so" : f.name), { dereference: false, verbatimSymlinks: true });
  }
  if (!mac && !android) {
    // the C++ runtime next to the program, for computers that do not have it installed
    const vs = "C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe";
    const base = execFileSync(vs, ["-latest", "-products", "*", "-property", "installationPath"], { encoding: "utf8" }).trim();
    const redist = join(base, "VC/Redist/MSVC");
    const crt = readdirSync(redist)
      .flatMap((v) => (existsSync(join(redist, v, "x64")) ? readdirSync(join(redist, v, "x64")).map((d) => join(redist, v, "x64", d)) : []))
      .filter((d) => /\.CRT$/.test(d))
      .sort()
      .at(-1);
    for (const f of ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]) cpSync(join(crt, f), join(out, f));
  }
  writeFileSync(stamp, LLAMA);
  rmSync(tmp, { recursive: true });
}
console.log("resources ready");
