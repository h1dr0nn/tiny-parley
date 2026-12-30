# Plan

Owners: **Claude** (lead: design, integration, checks), **Android agent** (Claude subagent, branch `android`), **agy** (cross-review of code, documents and data).
Where things stand is in HANDOFF.md. A phase starts only when everything in the one before has passed.

## Phase 1: Foundation

Goal: sound goes in, correct text with speakers comes out, nothing is lost.

| Task | Owner | State |
| --- | --- | --- |
| Choose the models and measure them (recognition, speakers, translation, summary) | Claude | done |
| Capture on Windows: microphones, computer audio, single apps | Claude | done, single app not tried with a real call |
| Recorder: tracks and journal on disk, recovery after a crash | Claude | to verify in the app |
| Language per sentence, from sound and from text | Claude | done, checked on a real bilingual video |

Passed when: engine tests pass; word error rate at most 11 % on the 40 + 40 test clips; a recording cut off by killing the app is finished at the next start.

## Phase 2: Features

Goal: both ways of recording work from start to documents.

| Task | Owner | State |
| --- | --- | --- |
| Meeting: live transcript, speakers, minutes | Claude | done |
| Translation: live, both directions | Claude | done |
| Edit, rename, merge, export, trash | Claude | to verify in the app |
| Summaries: local and cloud providers | Claude | local done; cloud needs the user's keys |
| Model downloads with resume and checksum | Claude | to verify in the app |
| Android version | Android agent | in progress |

Passed when: every item is exercised in the running app, not only in tests.

## Phase 3: Finish

Goal: something that can be installed and trusted.

| Task | Owner | State |
| --- | --- | --- |
| Interface: window frame, menu, settings, light and dark, English and Vietnamese | Claude | to verify in the app |
| Cross-review of code, documents and data, at most 3 rounds | agy, fixes by Claude | in progress |
| Changing sources and target language while recording | Claude | written, not tried |
| Windows installer, and a run of the release build | Claude | to do |
| README, CHANGELOG, licences | Claude | done, to review |

Passed when: the review has no open findings, the release build has no test features, tests pass, version tagged.

## Not possible here

- macOS: the code is written but no Mac was available. `.github/workflows/build.yml` builds it once the repository is on GitHub.
- Cloud summaries: need real API keys.
- Signing: needs certificates. Windows shows a SmartScreen warning until then.
