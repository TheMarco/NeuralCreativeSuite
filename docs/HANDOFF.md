# Engineering handoff · 31 December 2026

**Rollout state — source preview.** The tested path uses native SwiftUI on Apple silicon and one local Rust broker. The four editor bundles keep their existing identifiers. Opening pilot builds may use the same preferences as installed editors. Use copies of projects. The Hub development profile is separate from stable Hub data. The source preview includes no downloadable binaries, production enrollment, customer credential import or billed generation.

## Sources and build identity

Hub, client and Swift module are development version 0.1.0. The wire version is 1.0 and the database is version 2. Enrollment records the integration build version and hashes the exact local executables. The editor marketing versions below come from the built Info.plist files. The checkout hashes identify local work and do not imply an upstream tag.

| Product and development bundle ID | Starting revision | Local changes |
|---|---|---|
| Neural Hub 0.1.0 · `studio.neural.hub.development` | This repository | Broker, native SwiftUI manager and SDK |
| NeuralChroma Mac 1.7.3 · `org.neuralchroma.studio.swiftui` | `537057331dca` | `bbcb762d9e7f`, `c32291d` and the two working-tree hooks below |
| NeuralVektor 1.1.0 · `com.aianddesign.neuralvektor` | `ce78b1332184` | `15b0bc188eb9`, `b4d6a136d8` |
| Audacity Studio 4.1.1 · `org.audacityteam.audacity-studio` | `ab18e7d905f4` | `d5584654338d`, `cc4a64950` |
| OVP Studio 0.9.0 · `org.ovp.studio.macos` | `790c826bb511` | `d2e95e171872`, `d5ebd6b` |

Vektor's local baseline had advanced from the design's `cc1562591ec2`. The final Mac shell includes subsequent navigation work from `909a39c9c6`. Chroma's new Mac shell was being developed concurrently. Its `modernization/macos/Dock.swift` and `modernization/packaging/build_macos_release.sh` contain the Hub hooks alongside that work. [The two integration hunks](chroma-macos.patch) are saved here and already present locally. The patch requires the in-progress SwiftUI shell. It cannot reconstruct that shell from the older baseline. A reverse check verifies the current hooks without modifying either file.

**Legacy call sites removed — none.** Keep Chroma's direct transports, OAuth, stdio and recipe resolution, Vektor provider sessions, and both Audacity clients until their separate compatibility tests pass. OVP received no provider client or new V5 command. Its project import remains the authority. Inbound editing agents keep their existing boundaries. The pilot does not reroute a failed Hub request to an old client.

## Rebuild the Mac pilot

The assembled suite was tested on macOS 27.0.1, Apple M3 Max, 128 GiB. The manager targets macOS 14. Chroma targets 15. The local Vektor runtime declares macOS 27, and the bundled OVP FFmpeg tools also require 27. Treat this particular full kit as **Apple silicon, macOS 27**. It is ad hoc signed for development on this machine. Clean-machine compatibility is unverified.

The standalone build is in [README](../README.md). For the optional assembly below, first prepare the native runtimes and dependencies under each editor's own build instructions. Use Xcode, Rust 1.100.0, Node 22.23.4 and the editor toolchains. Set the example paths to your checkouts and run from the Hub checkout. The Chroma base bundle supplies the editing worker, resources and libraries. The Vektor base supplies a matching Node engine and its packaged native dependencies. Both source shells are recompiled. Omit `VEKTOR_MAC_APP` to run Vektor's regular build instead.

```sh
H="$PWD"
C="$HOME/src/NeuralChroma"
V="$HOME/src/Neural-Vektor"
A="$HOME/src/Audacity-Studio"
O="$HOME/src/OVP-Studio"
export NEURAL_CHROMA_CATALOG="$C/modernization/desktop/src/utils/mcpIntelligence.ts"
export RUSTUP_TOOLCHAIN=1.100.0
export CHROMA_MAC_APP="$C/_build-mac15/swiftui/NeuralChroma Mac.app"
export VEKTOR_MAC_APP="$H/dist/Neural Hub Pilot/Editors/NeuralVektor.app"
export STUDIO_AUDIO_PYTHON="$A/swiftui/build-engine/studio-audio-env/bin/python"
export NEURAL_HUB_DEV_ROOT="$(mktemp -d)"
export NEURAL_HUB_MAC_DIR="$(mktemp -d)/Neural Hub Pilot"
git -C "$C" apply --reverse --check "$H/docs/chroma-macos.patch"
scripts/suite-macos.sh "$C" "$V" "$A" "$O"
scripts/check-intake-macos.sh
"$C/_build-mac15/modernization/swift-worker-check" \
  "$NEURAL_HUB_MAC_DIR/Editors/NeuralChroma Mac.app/Contents" \
  "$C/modernization/fixtures/f0/f0.xcf"
```

The script refuses an existing destination. It stages app bundles there, verifies code signatures and enrolls the broker, manager and four SDK-bearing executables. The isolated root above applies to processes launched from that shell. To use a new folder from Finder, quit pilot apps, let the broker exit, then run that folder's **Register.command** with `NEURAL_HUB_DEV_ROOT` unset. This replaces the development enrollment for that user. Re-register all roles after any move or rebuild. The kit in `dist/Neural Hub Pilot` is already enrolled.

## Verification and evidence

Run from the Hub checkout with the editor roots above. The default verification flow includes the offline demo. The final command below is separate and makes three accountless network requests with synthetic inputs.

```sh
npm ci --ignore-scripts --prefix tools/catalog
cargo xtask verify
node --experimental-strip-types tools/catalog/check.ts "$C/modernization/desktop/src/utils/mcpIntelligence.ts"
node --check apps/manager/ui/app.js
python3 scripts/audit.py --chroma "$C" --vektor "$V" --audacity "$A" --ovp "$O"
cargo check --locked -p hub-client --target x86_64-pc-windows-msvc
(cd "$C/modernization/desktop" && node_modules/.bin/vitest run src/__tests__/mcpStudioDialog.test.tsx src/__tests__/inlineMcp.test.ts)
(cd "$V/studio/engine" && node --test --test-name-pattern='provider|MCP|external|hub |a large named' test/agent.test.mjs test/hub.test.mjs)
(cd "$A/desktop" && node --test test/providers.test.mjs)
(cd "$O/apps/desktop" && node_modules/.bin/vitest run src/mediaFile.test.ts)
(cd "$O" && cargo test --locked -p ovp-suite --lib media_import::tests && python3 scripts/release_docs.py)
cargo test -p hub-core google::tests::live -- --ignored --nocapture
```

- The Hub gate passed schema and generated TypeScript checks, catalog extraction, formatting, Clippy with warnings denied, 8 catalog tests and 18 Rust tests. All 6 categories and 9 historical definitions matched both the fixture and the Chroma source. The external transport audit passed with all four checkouts. The Windows SDK cross-check compiled. No Windows or Linux desktop environment was run.
- Focused editor tests passed for Chroma (13), Vektor (12), Audacity (10) and OVP (3 desktop and 2 Rust). Initial focused baseline runs passed 5, 6, 10 and 3 tests respectively. The subsets grew with changes. Desktop shell checks used the Mac host. OVP's V5 materials were regenerated and checked.
- The offline demo runs a real broker and five separately identified fixture processes. It checks one broker epoch, SVG and palette delivery, commit replay, a 48,000-sample WAV handoff, receipt replay and a conflicting receipt. The separate Swift check also rejects altered media and duplicate delivery through the C ABI. Claude reviewed broker state handling and handoff retries. Corrections include grant binding, expired-offer renewal, late acknowledgements and invalidating a timed-out stream.
- Interactive checks used isolated copies of the Mac apps and disposable projects. In Vektor the star became editable artwork at revision 2. Undo and redo reached revisions 3 and 4 with the manager closed. Rejecting the palette proposal preserved revision 4. In Chroma the foreground stayed unchanged until choosing a role. Both apps showed primary `#00687A` for the same Google seed. The XCF worker round trip returned 1024 × 768 pixels. The permission shortcut opened a Vektor-only view, and the offline font lookup marked Inter as installed.
- Audacity reviewed and added a one-second 440 Hz take, then undid the edit. The explicit handoff imported a 96,044-byte WAV into an OVP project at revision 1. The timeline stayed empty. Reopening preserved the media and a second intake found nothing pending. These GUI checks occurred during development. Later packaging and receipt changes received the focused checks above.

### Live provider record

On 31 December 2026, `design.googleapis.com/mcp` answered all three tests without an account, API key or supplied credential. The discovery probe returned method-not-found and the initialized protocol was 2025-11-25. No region was selected. The tests requested no billed generation. No provider billing account was consulted.

| Google Design operation | Test input | Observed result |
|---|---|---|
| `generate_color_scheme` | `#16697A` | Named Material roles, 67 roles observed in the Swift check |
| `search_fonts` | Web, `en_Latn` | Family names |
| `search_icons` | Tag `home` | Symbol names |

Only names are exposed for font and symbol search. No outside assets are installed. Other providers remain unavailable in Hub until individually certified.

### Redacted migration and rollback

`cargo test -p hub-core migration::tests::resume_and_reverse` exercises one synthetic Chroma BFL source and an isolated memory vault. A locked vault blocked activation. Unlocking allowed one activation. A stale source was rejected. Three reopens preserved the same connection and receipt. An explicit reversal returned dispatch to legacy and the journal retained the reverted state. The secret canary did not appear in the checked files. No customer records were moved or deleted.

A separate simulated provider recorded one submission worth three fictitious credits. A lost reply stayed `outcome_unknown` after reopen. There was no automatic resubmission. The version 1 to 2 database test verified the SQLite backup including WAL contents. A future schema was refused.

To roll back the pilot, close the pilot apps and start the original binaries. Development state is in `~/Library/Application Support/NeuralHub-development`, with per-editor inboxes under `NeuralHub-<editor>-development`. Preserve these directories with their SQLite sidecars and any saved media. Re-enrolling an older build requires a compatible schema. Do not replace a live database with a backup. Real credential cutover, refresh ownership transfer and production rollback are still untested.

## Performance observations

Six fresh broker processes with new databases and warm filesystem caches reported socket availability after 455, 326, 257, 367, 323 and 346 ms. The median was 336 ms, nearest-rank p95 was 455 ms and population standard deviation was 59 ms. These were incremental 0.1.0 development builds during implementation. The demo times the endpoint separately from a full editor launch.

Run `python3 scripts/measure-idle-macos.py` against an assembled kit for a five-minute isolated run. With its manager closed, the pilot broker exited cleanly after 305.1 seconds. Across 60 process samples five seconds apart, mean reported CPU was 0.010% and median, p95 and maximum sampled RSS were each 10.62 MiB. The measurement used an isolated enrollment of the build before the final permissions shortcut. It excludes other processes and can miss peaks between samples.

The host has substantially more memory than the 8 GiB reference Mac. These measurements leave the reference-machine, Windows, Linux, editor-startup, 1,000-operation catalog, whole-tree RSS, transfer-memory and recording benchmarks open.

## Release decision

**Hub is a required dependency for the new editor installers.** A compatible installed Hub should be reused. Canceling installation of a required Hub cancels editor installation. Standalone development builds and existing releases retain their behavior. No compatibility sunset is scheduled. The 26 scenario groups in the design require evidence on shipping variants. The current checks cover individual behaviors within those groups. The release gate remains open.

| Scope | Evidence still required for release |
|---|---|
| All platforms | Signed installer and SDK packages, pinned release dependencies, production identity and vault validation, catalog signing and recovery, install and upgrade tests, independent inbound-agent smoke tests, simultaneous restart and mixed-version testing |
| Provider accounts | A complete browser OAuth exchange, key and session lifetime UI, tenant selection, real transfer of credential ownership, custom HTTP and stdio review, certified uploads and paid adapters, end-to-end billing reconciliation and fair scheduling under load |
| Chroma | Land the native shell and two hooks together. Reconcile real configuration variants, disabled and custom records, aliases, masks, old recipes and chain steps. Exercise crash recovery at every vault and journal boundary. |
| Vektor | Certify a constrained paid vector operation and the complete hostile-response matrix. Existing chat, native tracing and inbound tools stay local. |
| Audacity | Verify both storage contracts, guided provider coverage, sample-aligned multi-stem imports, rename and undo behavior, live recording stress and matched dropout measurements. |
| OVP | Exercise project switches and branch changes during import, interrupted project commits, agent pause and revocation, and licensed externally generated media on each shell. Keep approval and placement inside OVP. |
| Platform QA | Run the Windows and Linux CI jobs and native interactive tests. Exercise Mac signing, distribution and clean installs on each supported target. Check accessibility and supported deployment versions. |

The bundled catalog does not provide live dispatch for Recraft, the historical Chroma services or paid audio services. The local font index is a small selection. Signed font pack installation and Material Symbols asset resolution are outstanding. The SDK path used here is a development override. Do not point a production editor at the debug broker.
