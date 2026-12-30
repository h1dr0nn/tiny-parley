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
const coreml = {
  "segmentation-3.0.mlmodelc/model.mil": "cb2ee400e54e7cd1ba1dfac3d60dc36c3d01f0152e5d4a559f7873eb7715d96f",
  "segmentation-3.0.mlmodelc/coremldata.bin": "ac710fb9bcd0310d0c40fd82f2350ca5287b18596da33470bf5185be148aad81",
  "segmentation-3.0.mlmodelc/weights/weight.bin": "c3189a64946c75bc24fcb98afe89ad78c52bdbadfdf65e857fb1b81e2cc9fbb2",
  "segmentation-3.0.mlmodelc/analytics/coremldata.bin": "129d4f2316a01d29c2636cb72fea64880086685250918bd6a89ea2b770286e68",
  "segmentation-3.0-b32.mlmodelc/model.mil": "cb2ee400e54e7cd1ba1dfac3d60dc36c3d01f0152e5d4a559f7873eb7715d96f",
  "segmentation-3.0-b32.mlmodelc/coremldata.bin": "ac710fb9bcd0310d0c40fd82f2350ca5287b18596da33470bf5185be148aad81",
  "segmentation-3.0-b32.mlmodelc/weights/weight.bin": "c3189a64946c75bc24fcb98afe89ad78c52bdbadfdf65e857fb1b81e2cc9fbb2",
  "segmentation-3.0-b32.mlmodelc/analytics/coremldata.bin": "129d4f2316a01d29c2636cb72fea64880086685250918bd6a89ea2b770286e68",
  "segmentation-3.0-b64.mlmodelc/model.mil": "d2d35b55977eb6631cfb456eb67e8a771e834ac972ae051196ec68e9cacd9bac",
  "segmentation-3.0-b64.mlmodelc/coremldata.bin": "0460ffe22d22a0ae0dc86c0cc22d94c074f29bbd6be1434707a66b5e154796c8",
  "segmentation-3.0-b64.mlmodelc/weights/weight.bin": "0b8ef91e4a97b435f0f3a4bb66ca647ff53820edc4cb747c242413045a4aaa56",
  "segmentation-3.0-b64.mlmodelc/analytics/coremldata.bin": "7497fe39c383a49061eae9ebb3052a59360752ee96deeee46ae701f9afbd6e4d",
  "wespeaker-fbank.mlmodelc/model.mil": "acee98c155b533afa6a7eb3d5e2158cb4005f85999be06f12276f94c7fab9d34",
  "wespeaker-fbank.mlmodelc/coremldata.bin": "4241bd2543b6face59368f98e9cb7a049c46db8cc5ebd70a12814d3382324ede",
  "wespeaker-fbank.mlmodelc/weights/weight.bin": "27396cb0afdd09164a9d6b2dbd10688bed15230948b3e0a6692ec490c03ae4d7",
  "wespeaker-fbank.mlmodelc/analytics/coremldata.bin": "b4a6a692403029bf4d417d17ba0e43ab89482e9d862d4ed7d897b309d7455910",
  "wespeaker-fbank-b32.mlmodelc/model.mil": "acee98c155b533afa6a7eb3d5e2158cb4005f85999be06f12276f94c7fab9d34",
  "wespeaker-fbank-b32.mlmodelc/coremldata.bin": "4241bd2543b6face59368f98e9cb7a049c46db8cc5ebd70a12814d3382324ede",
  "wespeaker-fbank-b32.mlmodelc/weights/weight.bin": "27396cb0afdd09164a9d6b2dbd10688bed15230948b3e0a6692ec490c03ae4d7",
  "wespeaker-fbank-b32.mlmodelc/analytics/coremldata.bin": "b4a6a692403029bf4d417d17ba0e43ab89482e9d862d4ed7d897b309d7455910",
  "wespeaker-fbank-30s.mlmodelc/model.mil": "34a76696a6318312ce0557b93e0d4defabfdbc540a682ae5dfbdc80d1f52f52d",
  "wespeaker-fbank-30s.mlmodelc/coremldata.bin": "d52fb49c6521e14c9366e0194e1e91f4550d8ba39d31e03e72bfe014b1e826fe",
  "wespeaker-fbank-30s.mlmodelc/weights/weight.bin": "27396cb0afdd09164a9d6b2dbd10688bed15230948b3e0a6692ec490c03ae4d7",
  "wespeaker-fbank-30s.mlmodelc/analytics/coremldata.bin": "413a9d484295f712f6a496624abd9a663e72149d2fe43f8ad101dc1dc09981d0",
  "wespeaker-multimask-tail-b32.mlmodelc/model.mil": "15af971119deecf2729de0c32a9f9af17cf6769cf3a10d45ada114ddd7c54d3b",
  "wespeaker-multimask-tail-b32.mlmodelc/coremldata.bin": "5e5467edd5d317c287cfa06474216990b8dfff1b7f6e725fb2e238a2264d8b16",
  "wespeaker-multimask-tail-b32.mlmodelc/weights/weight.bin": "18f777be6e47d2d9d5792d475457add3b71a677814ac66cadc90e5410d14b252",
  "wespeaker-multimask-tail-b32.mlmodelc/analytics/coremldata.bin": "77b60e64442b2140adebed82813bf619f76d92c9f419639093a50a27744ac14b",
  "wespeaker-voxceleb-resnet34-tail.mlmodelc/model.mil": "630709365400a429358025104c67a240ae9dc5c555dd9f9c72203be33ca51fc6",
  "wespeaker-voxceleb-resnet34-tail.mlmodelc/coremldata.bin": "7e35919b7985082e3fe0fa8554679632383ef815f863f29a133a23a0bf17898a",
  "wespeaker-voxceleb-resnet34-tail.mlmodelc/weights/weight.bin": "18f777be6e47d2d9d5792d475457add3b71a677814ac66cadc90e5410d14b252",
  "wespeaker-voxceleb-resnet34-tail.mlmodelc/analytics/coremldata.bin": "07abd12d7cdb8af793b6d439b40bd9e5c1f44b9eb69cbb3d3d272f494a77a556",
  "wespeaker-voxceleb-resnet34-tail-b3.mlmodelc/model.mil": "630709365400a429358025104c67a240ae9dc5c555dd9f9c72203be33ca51fc6",
  "wespeaker-voxceleb-resnet34-tail-b3.mlmodelc/coremldata.bin": "7e35919b7985082e3fe0fa8554679632383ef815f863f29a133a23a0bf17898a",
  "wespeaker-voxceleb-resnet34-tail-b3.mlmodelc/weights/weight.bin": "18f777be6e47d2d9d5792d475457add3b71a677814ac66cadc90e5410d14b252",
  "wespeaker-voxceleb-resnet34-tail-b3.mlmodelc/analytics/coremldata.bin": "07abd12d7cdb8af793b6d439b40bd9e5c1f44b9eb69cbb3d3d272f494a77a556",
  "wespeaker-voxceleb-resnet34-tail-b32.mlmodelc/model.mil": "630709365400a429358025104c67a240ae9dc5c555dd9f9c72203be33ca51fc6",
  "wespeaker-voxceleb-resnet34-tail-b32.mlmodelc/coremldata.bin": "7e35919b7985082e3fe0fa8554679632383ef815f863f29a133a23a0bf17898a",
  "wespeaker-voxceleb-resnet34-tail-b32.mlmodelc/weights/weight.bin": "18f777be6e47d2d9d5792d475457add3b71a677814ac66cadc90e5410d14b252",
  "wespeaker-voxceleb-resnet34-tail-b32.mlmodelc/analytics/coremldata.bin": "07abd12d7cdb8af793b6d439b40bd9e5c1f44b9eb69cbb3d3d272f494a77a556",
  "wespeaker-chunk-emb-p1s-w21.mlmodelc/model.mil": "61f48809599ce8e7ebbb6bbd02c5298d61089e4f092f764c8b066e5988da169f",
  "wespeaker-chunk-emb-p1s-w21.mlmodelc/coremldata.bin": "31e3299dfb25d8165c0e7783f753d323572f988406dda7970310b9cc8f9d313f",
  "wespeaker-chunk-emb-p1s-w21.mlmodelc/weights/weight.bin": "a2e7c10340339c18bb7bddeb952f9b36b081d09bb15b372d6003a46667fb7d7e",
  "wespeaker-chunk-emb-p1s-w21.mlmodelc/analytics/coremldata.bin": "1387900f3e56403c2f81861c3b93ec69028cb9a29fe73ad2fbc03433a4003e5b",
  "wespeaker-chunk-emb-p1s-w36.mlmodelc/model.mil": "1c9618aba9457b30e095f6fbbeed9b40787d415854150146b7ec1f91e048edf2",
  "wespeaker-chunk-emb-p1s-w36.mlmodelc/coremldata.bin": "a16ac9accd7f945b02d03cd3b15885152d698cdb87e4ac3641350882d308f87c",
  "wespeaker-chunk-emb-p1s-w36.mlmodelc/weights/weight.bin": "35c2339da4c98b2f76140611c549608b3087277cd0de4e81456e55b0d4c15cd3",
  "wespeaker-chunk-emb-p1s-w36.mlmodelc/analytics/coremldata.bin": "7a5a434d7a10e7903a8a4ccd52227139870f41dc5a76e907d6a83ca7ba24779e",
  "wespeaker-chunk-emb-p1s-w51.mlmodelc/model.mil": "9390b75222de14826f908633fe3d5cf5cb17f37069edf94d5c66e903aeb0d047",
  "wespeaker-chunk-emb-p1s-w51.mlmodelc/coremldata.bin": "d67e24cf8b151090f18a99031511f4a7fe8185b32503afcdadbb986b12f0c901",
  "wespeaker-chunk-emb-p1s-w51.mlmodelc/weights/weight.bin": "c4cd6f10933cf89fbcc6e2c7b5060b584e33cd7f446dadfbcabca3cea6ada4ee",
  "wespeaker-chunk-emb-p1s-w51.mlmodelc/analytics/coremldata.bin": "9b46b26429aa1b0f585cf919335995bfa272c49398d5f06bf8e882ff446cb2a9",
  "wespeaker-chunk-emb-p1s-w81.mlmodelc/model.mil": "ad8a5a72c351a532d30dde0cf13c9e951c1e7cab5bbfc43c18bf7cc174fd6878",
  "wespeaker-chunk-emb-p1s-w81.mlmodelc/coremldata.bin": "420854829b005a33bb865bfe9f7796124f7c4b368c440302155f94764e365b97",
  "wespeaker-chunk-emb-p1s-w81.mlmodelc/weights/weight.bin": "a7b2228cae71118b65b325492fc7a8d4c3120913d532ef234ad2857c2f5a82c1",
  "wespeaker-chunk-emb-p1s-w81.mlmodelc/analytics/coremldata.bin": "2c6ee3bf20d79830dafbf6c082d6183ab9487684896549ccc0db3f4a866edf79",
  "wespeaker-chunk-emb-p1s-w111.mlmodelc/model.mil": "46f7ede43705b74e626693fc7d01b7cc21652bf0fdf95888f388374932d9ee34",
  "wespeaker-chunk-emb-p1s-w111.mlmodelc/coremldata.bin": "7ca6093680e486d7c0a9c13bfdf21fafd77dc08ec345a43981aa0ac1131e54a1",
  "wespeaker-chunk-emb-p1s-w111.mlmodelc/weights/weight.bin": "b4c0cb7d03b8fd43923a3a4c002321d381113789a27273aa070da4eae693f3c7",
  "wespeaker-chunk-emb-p1s-w111.mlmodelc/analytics/coremldata.bin": "0182f87233c3333be26446c1134f21145d0dc7c8a0ea97e09fb88fdafdcffce4",
};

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

if (mac) for (const [n, sum] of Object.entries(coreml)) files[`speakrs/${n}`] = sum;

for (const [name, sum] of Object.entries(files)) {
  const path = join(root, "models", name);
  if (existsSync(path) && sha(readFileSync(path)) === sum) continue;
  console.log(name);
  const speaker = name.startsWith("speakrs/");
  const b = speaker ? await get(`${SPEAKERS}/${name.slice(8)}`) : gunzipSync(await get(`${ASR}/${name}.gz`));
  if (sha(b) !== sum) throw new Error(`checksum mismatch: ${name}`);
  put(path, b);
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
