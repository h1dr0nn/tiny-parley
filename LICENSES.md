# Third-party notices

Tiny Parley is released under the MIT License, © 2026 h1dr0n. It contains or downloads the work of others, listed here with their licences.

## Shipped with the app

| Part | Author | Licence | Source |
| --- | --- | --- | --- |
| TinyASR (speech recognition library, Vietnamese and English/Russian/Ukrainian models, language detection model) | dkaraush | Apache-2.0 | https://github.com/dkaraush/tinyasr |
| Silero VAD (speech detection model) | Silero Team | MIT | https://github.com/snakers4/silero-vad |
| speakrs (speaker diarization) | speakrs authors | Apache-2.0 | https://crates.io/crates/speakrs |
| pyannote community-1 (speaker diarization pipeline) | pyannoteAI, Hervé Bredin | CC-BY-4.0 | https://huggingface.co/pyannote/speaker-diarization-community-1 |
| pyannote segmentation-3.0 (speaker segmentation model) | Hervé Bredin | MIT | https://huggingface.co/pyannote/segmentation-3.0 |
| WeSpeaker VoxCeleb ResNet34-LM (speaker embedding model) | WeSpeaker authors | CC-BY-4.0 | https://huggingface.co/pyannote/wespeaker-voxceleb-resnet34-LM |
| llama.cpp (runs the language models) | ggml authors | MIT | https://github.com/ggml-org/llama.cpp |
| LLVM OpenMP runtime (used by llama.cpp) | LLVM Project | Apache-2.0 with LLVM exception | https://openmp.llvm.org |
| Microsoft Visual C++ runtime (Windows only) | Microsoft | Visual Studio redistributable terms | https://visualstudio.microsoft.com |
| Symphonia (reads audio and video files) | Philip Deljanov | MPL-2.0 | https://github.com/pdeljanov/Symphonia |
| ropus (decodes Opus) | Martin Davidson, after Xiph.Org's libopus | BSD-3-Clause | https://crates.io/crates/ropus |
| ONNX Runtime | Microsoft | MIT | https://github.com/microsoft/onnxruntime |
| AndroidX and Material Components (Android only) | The Android Open Source Project, Google | Apache-2.0 | https://github.com/androidx/androidx, https://github.com/material-components/material-components-android |
| Kotlin standard library (Android only) | JetBrains | Apache-2.0 | https://github.com/JetBrains/kotlin |
| Inter (typeface) | The Inter Project Authors | OFL-1.1 | https://github.com/rsms/inter |
| Tauri | Tauri Programme | Apache-2.0 or MIT | https://github.com/tauri-apps/tauri |
| React | Meta Platforms | MIT | https://github.com/facebook/react |
| zustand | Poimandres | MIT | https://github.com/pmndrs/zustand |

The models under CC-BY-4.0 were converted to other file formats by the speakrs project. The terms of CC-BY-4.0 are at https://creativecommons.org/licenses/by/4.0/legalcode.

The full licence texts of the Rust and JavaScript libraries are in `third-party.txt` beside this file. The Rust libraries compiled into the app are under MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, MPL-2.0, BSL-1.0, CC0-1.0 and CDLA-Permissive-2.0. Those under MPL-2.0 (cssparser, cssparser-macros, dtoa-short, option-ext, selectors, symphonia) are used unmodified; their source is on https://crates.io.

## Downloaded when the user asks for it

| Part | Author | Licence | Source |
| --- | --- | --- | --- |
| Hy-MT3 1.8B (translation) | Tencent | Apache-2.0 | https://huggingface.co/tencent |
| Gemma 4 E2B (summaries) | Google DeepMind; GGUF by Unsloth | Apache-2.0 | https://huggingface.co/unsloth/gemma-4-E2B-it-qat-GGUF |
| Qwen3.5 4B (summaries) | Alibaba Cloud | Apache-2.0 | https://huggingface.co/Qwen |

The text of the Apache License 2.0 is at https://www.apache.org/licenses/LICENSE-2.0.

## MIT License

Applies to these parts, which have no licence file of their own in the app:

- llama.cpp: Copyright (c) 2023-2026 The ggml authors
- Silero VAD: Copyright (c) 2020-present Silero Team
- ONNX Runtime: Copyright (c) Microsoft Corporation
- pyannote segmentation-3.0: Copyright (c) 2023 CNRS

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
