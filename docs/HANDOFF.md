# Neural Creative Suite engineering notes

**Version 0.2.0 · local Mac installers**

The tested path uses native SwiftUI on Apple silicon and one local Rust broker. The four editor bundles keep their existing identifiers. Opening these apps may use the same preferences as installed editors. Use copies of projects. The Hub development profile is separate from stable Hub data. The repository includes no downloadable binaries, production enrollment, customer credential import or billed generation.

## Website, manuals and interactive help

The [suite website](https://themarco.github.io/NeuralCreativeSuite/) and Neural Hub share this repository. The editor sources remain in the four repositories below. [The build manifest](../website/sources.json) pins the documentation and credits to the editor revisions used for this set of Mac builds. See [the website build instructions](../website/README.md) for the portable export.

The complete Mac kit includes five searchable offline manuals. The public source on this branch builds Hub 0.2.0 (7) with Apps and Connections. A separate local kit, 0.2.0 (9), adds Local AI, contextual Ask and an optional shared model. The public website links to the existing independent releases. The suite update list is empty until compatible packages are published.

### How to verify the combined build

Use a single set of installers built from the integrated revisions. The existing installation check exercises each editor as the first install, then all four in the same profile. It also checks cancellation, registration, reuse and recovery. This simulates fresh folders on the development Mac. Repeat on a clean Mac without development tools or prior app support files before release.

1. Start with **Install Neural Hub**. Install an editor from **Apps**. Confirm its version and open it. Switch to a newer kit, check for updates, cancel an update, then complete it and verify the project still opens. In a separate clean account, install any editor first. Cancel the required Hub install and verify neither app was installed. Try again and accept. Install the other three and verify all four open the same Hub.
2. Connect a provider once, run an applicable operation from each supported editor, quit and relaunch, then disconnect it. Check the other editors reflect both changes. Verify existing projects and account settings survive an upgrade.
3. Disconnect the network. Open each editor’s own manual and Hub Help from its Help menu. Search and switch guides. Confirm the editors still open and save a small project with no model installed.
4. Open Ask with no model in each editor. Install one optional model in Hub after reviewing its terms. Confirm that all four editors reuse the same files, each gives help for the active editor and requests no second download. Test an interrupted download and retry. Remove the model from Hub and repeat the offline manual checks.

Run [the real-model client test](Shared%20Help.md#build-and-test-the-optional-helper) in a disposable profile with all four editor checkouts. It uses an existing file and makes no network requests. Live download interruption and an independent clean Mac still need hands-on checks. Current connections last for the Hub session, so account reuse across a Hub restart also remains open.

### Apps and Local AI

Build 9 brings the Apps panel and shared help together. If upgrading from an earlier kit, run the new standalone Hub installer first. An older manager may reject a package containing the new model helper. Install or reinstall the four editors from the same folder.

After building the SDK, run [the manager routing check](../scripts/check-manager-routes-macos.sh). It replays snapshots with creation requests, an explicit help or access page, and a delayed installer review. An older request should stay under **Waiting for you** while a later one can still open Discover. The installer review belongs to the window. It can finish loading on any page and waits while the model license is open.

### Repeating the shared help walkthrough

Use a disposable Mac account with the four editors. Leave the network disconnected for these checks. Use **Open Demo** in OVP Studio, a new document in NeuralVektor, and an empty window in each of the other two editors. Open **Help → Ask…**, type the question, then choose **Show me**.

| App | Question | What to check |
| --- | --- | --- |
| OVP Studio | How do I do color grading? | **White balance · Temp** explains which way to move the slider and when to leave it alone. |
| NeuralChroma | How do I crop? | The guide points to the folder button to open a photo before asking you to choose Crop. |
| NeuralVektor | How do I group shapes? | The guide explains how to select two shapes in Layers before using Group. |
| Audacity Studio | How do I make a selection quieter? | **Get ready** directs you to **Import Audio** before the steps for selecting and adjusting a passage. |

For the second pass, use a verified test installation of LFM3 in Hub. In each fresh editor, check that local AI starts off. Turn it on, repeat the question and wait for the reading highlight. Open **Neural Hub → Local AI**. All four editors should appear as enabled for one installation. Turn off Studio. The other three should stay on. Choose **Remove model…** and check that the warning names only those three editors. Cancel once and verify the model remains. In the disposable account, confirm removal and repeat the four questions. The guides must still work.

**Local Mac builds 7 and 8.** The installed editors passed the walkthrough with outgoing internet connections blocked. The test profile held one model file with all four editors enabled and none after removal. A search of the Hub database and its journal found none of the four question strings. The separate build 7 [concurrent client test](Shared%20Help.md#build-and-test-the-optional-helper) returned an eligible passage for each of 320 requests. Four controlled questions also returned their expected passage. These checks establish that the answers stay within the guide. They do not measure how often a beginner would choose the same highlight.

**Upgrading to build 8.** Two development builds of Hub 0.2.0 used the number 7. Only the shared help build had a registered model helper. Setup upgraded both variants and the earlier build 6 in temporary profiles. The upgrade from the three-role preview preserved all four editor registrations. To repeat the older two-role check, set `NEURAL_HUB_PRE_HELP_APP` to the path of a signed build 6 or 7 without the helper before running `scripts/check-installers-macos.sh`. The check copies that app into a temporary folder. It first verifies refusal without enrollment, then registers the copy and checks the upgrade.

**Upgrade results.** In a temporary Mac profile, the build 7 manager recognized all five setup packages from build 9. Selecting any editor first brought up the Hub upgrade. Canceling preserved the two Hub entries and the four editor registrations. Running the new installer preserved the installer folder, kept those editors and registered the model helper. All four editors in this kit had new executables under their existing version numbers. Choosing **Reinstall** in Apps replaced them. On relaunch, the seven executable registrations matched and no updates were offered.

**Shared help results.** The help integration tested offline walkthroughs, one shared model file, per-editor enablement and fallback after removing the model. Work on answer quality continues separately. The installer and routing tests on this branch exercise the update path and the manager’s UI. They do not download model weights. Production account persistence and full migration checks remain open. Current provider sessions end when Hub quits.

## Sources and build identity

Hub, client and Swift module are development version 0.2.0. The wire version is 1.0 and the database is version 2. Enrollment records the integration build version and hashes the exact local executables. The following table identifies the source checkouts for the Mac kit. Each editor started from `codex/neural-hub` and uses `codex/shared-help` for this kit. The base revisions identify the pre-integration source. These versions have no release tags.

| Product | Development bundle ID | Base revision |
|---|---|---|
| Neural Hub 0.2.0 | `studio.neural.hub.development` | This repository |
| [NeuralChroma Mac 1.8.0](https://github.com/TheMarco/NeuralChroma/tree/codex/neural-hub) | `org.neuralchroma.studio.swiftui` | `537057331dca` |
| [NeuralVektor 1.2.0](https://github.com/TheMarco/Neural-Vektor/tree/codex/neural-hub) | `com.aianddesign.neuralvektor` | `ce78b1332184` |
| [Audacity Studio 4.2.0](https://github.com/TheMarco/Audacity-Studio/tree/codex/neural-hub) | `org.audacityteam.audacity-studio` | `ab18e7d905f4` |
| [OVP Studio 0.10.0](https://github.com/TheMarco/OVP-Studio/tree/codex/neural-hub) | `org.ovp.studio.macos` | `790c826bb511` |

Use the complete Chroma integration branch. It contains the native shell, the shared SDK integration and the build hooks. The [early patch](chroma-macos.patch) only documents the first integration and should be skipped when building from the branch. The optional reading model now runs only in Hub. Editor-specific walkthroughs and offline search still run in the editor. The Windows and Linux sources follow the editor versions above except for Audacity Studio Desktop, which uses 0.6.0. The public downloads remain on the previous releases.

**Provider compatibility.** Keep Chroma's direct transports, OAuth, stdio and recipe resolution, Vektor provider sessions, and both Audacity clients until their separate compatibility tests pass. OVP received no provider client or new V5 command. Its project import remains the authority. Inbound editing agents keep their existing boundaries. Hub does not reroute a failed Hub request to an old client.

## Rebuild the Mac suite

The assembled suite was tested on macOS 27.0.1, Apple M3 Max, 128 GiB. The manager targets macOS 14. Chroma targets 15. The local Vektor runtime declares macOS 27, and the bundled OVP FFmpeg tools also require 27. Treat this particular full kit as **Apple silicon, macOS 27**. It is ad hoc signed for development on this machine. Clean-machine compatibility is unverified.

The standalone build is in [README](../README.md). For the optional assembly below, first prepare the native runtimes and dependencies under each editor's own build instructions. Use Xcode, Rust 1.100.0, Node 22.23.4 and the editor toolchains. Set the example paths to your checkouts and run from the Hub checkout. The Chroma base bundle supplies the editing worker, resources and libraries. The Vektor base supplies a matching Node engine and its packaged native dependencies. Both source shells are recompiled. Omit `VEKTOR_MAC_APP` to run Vektor's regular build instead.

If the active Homebrew libraries target a newer macOS, use a compatible Qt SDK or point `STUDIO_QT_FRAMEWORKS` at matching Qt frameworks for the cached Audacity engine. For OVP, `OVP_RUNTIME_LIBRARIES` accepts a colon-separated list of absolute paths to compatible, versioned Homebrew dylibs. Both choices affect the staged bundle only. The installer builder checks required helpers and linked libraries and uses the highest deployment target it finds for the current architecture. Check the generated `Compatibility.json` against the installation guide before distributing a build.

```sh
H="$PWD"
C="$HOME/src/NeuralChroma"
V="$HOME/src/Neural-Vektor"
A="$HOME/src/Audacity-Studio"
O="$HOME/src/OVP-Studio"
export NEURAL_CHROMA_CATALOG="$C/modernization/desktop/src/utils/mcpIntelligence.ts"
export RUSTUP_TOOLCHAIN=1.100.0
export CHROMA_MAC_APP="$C/_build-mac15/swiftui/NeuralChroma Mac.app"
# Use the editor’s regular build and its current engine by default.
unset VEKTOR_MAC_APP
export STUDIO_AUDIO_PYTHON="$A/swiftui/build-engine/studio-audio-env/bin/python"
export NEURAL_HUB_DEV_ROOT="$(mktemp -d)"
export NEURAL_HUB_MAC_DIR="$(mktemp -d)/Neural Creative Suite"
# Full kits require all five manuals. Use the shared help checkouts.
export SUITE_VIDEO="$O" SUITE_IMAGE="$C" SUITE_AUDIO="$A" SUITE_VECTOR="$V"
(cd "$O" && python3 website/build.py)
python3 website/build.py
python3 website/verify.py
export NEURAL_SUITE_GUIDES="$PWD/target/site"
scripts/suite-macos.sh "$C" "$V" "$A" "$O"
scripts/check-installers-macos.sh "$NEURAL_HUB_MAC_DIR/Installers"
scripts/check-intake-macos.sh
"$C/_build-mac15/modernization/swift-worker-check" \
  "$NEURAL_HUB_MAC_DIR/Editors/NeuralChroma Mac.app/Contents" \
  "$C/modernization/fixtures/f0/f0.xcf"
```

Set `NEURAL_SUITE_GUIDES` to the trusted, verified portable site export before building to include all five manuals. Hub stores the collection once under `Contents/Resources/SuiteGuides`. The Swift SDK locates it through the enrolled manager, even when the broker is offline. A standalone checkout without the export uses the bundled Hub quick start and the original editor help destinations.

The script refuses an existing destination. It builds the editor apps as inputs and writes **Installers** with one standalone Hub installer and four editor installers. Use the installers for local setup. The raw apps in **Editors** are build inputs. Packaging uses a temporary enrollment unless an explicit development root is supplied. The `Register.command` script is for developers who need to register a complete raw kit. It replaces the whole development enrollment.

Each installer verifies the packages before changing any app, stages Hub before the editor, and atomically publishes the updated registration. A private setup lock coordinates installers and `Register.command`. The broker reads new editor registrations on each connection and keeps the running manager and broker identities fixed. Changing either Hub executable requires the background service to be stopped. If setup is interrupted during a replacement, reopen the installer to recover the previous copy before continuing.

### Managing apps from Hub

Setup remembers its local installer folder in the development profile. The **Apps** view reads that folder and the enrolled app identities. Keep the original installer names. Point **Change Folder…** at a newer kit to test updates without changing a public release. The manager reuses the same installation engine as standalone setup. It checks the active Hub under the setup lock before changing an editor. To replace Hub itself, use its separate installer after quitting Hub.

On **Check for Updates**, the manager requests the [Mac update list](../website/macos-updates.json) from the broker. The broker accepts only an authenticated manager with no request parameters, enforces Offline Mode and reads at most 32 KiB from the fixed HTTPS endpoint. It rejects redirects and uses no account credentials. Public records can point to a release page under the product’s GitHub repository. They cannot choose an arbitrary host or launch a package. Keep the list empty until compatible releases exist. A local installer’s ad hoc signature checks integrity. Only choose packages from a trusted source.

Hub 0.2.0 build 7 can list later kits that keep the same installer format and add the shared model runtime from build 9. Apps hands these updates to the new standalone Hub installer. The current installation engine refuses to unpack unfamiliar components. Earlier build 8 lacks the Apps view, so it is excluded from this upgrade path.

For isolated tests set `NEURAL_HUB_DEV_ROOT` to a new private absolute directory before launching the manager and installer. Setup will use an Applications subfolder there. Never put this environment variable in the global login environment.

These checks apply to the development profile only. Ad hoc signatures and local enrollment cannot establish a public publisher’s identity. The distribution build needs its own trust chain and stable signed registration.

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
- With Homebrew and internet access blocked, the packaged OVP tools created and inspected a 128 × 64 PNG, and Vektor’s bundled Inkscape converter exported a PDF containing that image and a vector shape. This check covers the converter and its linked libraries. It does not certify Inkscape’s unrelated command-line programs or Python extensions. Audacity’s engine passed the native import and stem-batch checks with `--without-ffmpeg` using the packaged Qt frameworks. Additional FFmpeg export formats remain optional in Audacity.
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

Font and symbol searches return names. Hub does not install outside assets. Other providers can connect and list their tools. Paid generation still uses each editor’s existing account.

### Redacted migration and rollback

`cargo test -p hub-core migration::tests::resume_and_reverse` exercises one synthetic Chroma BFL source and an isolated memory vault. A locked vault blocked activation. Unlocking allowed one activation. A stale source was rejected. Three reopens preserved the same connection and receipt. An explicit reversal returned dispatch to legacy and the journal retained the reverted state. The secret canary did not appear in the checked files. No customer records were moved or deleted.

A separate simulated provider recorded one submission worth three fictitious credits. A lost reply stayed `outcome_unknown` after reopen. There was no automatic resubmission. The version 1 to 2 database test verified the SQLite backup including WAL contents. A future schema was refused.

To roll back, close the suite apps and start the original binaries. Development state is in `~/Library/Application Support/NeuralHub-development`, with per-editor inboxes under `NeuralHub-<editor>-development`. Preserve these directories with their SQLite sidecars and any saved media. Re-enrolling an older build requires a compatible schema. Do not replace a live database with a backup. Real credential cutover, refresh ownership transfer and production rollback are still untested.

## Performance observations

Six fresh broker processes with new databases and warm filesystem caches reported socket availability after 455, 326, 257, 367, 323 and 346 ms. The median was 336 ms, nearest-rank p95 was 455 ms and population standard deviation was 59 ms. These were incremental 0.1.0 development builds during implementation. The demo times the endpoint separately from a full editor launch.

Run `python3 scripts/measure-idle-macos.py` against an assembled kit for a five-minute isolated run. With its manager closed, the broker exited cleanly after 305.1 seconds. Across 60 process samples five seconds apart, mean reported CPU was 0.010% and median, p95 and maximum sampled RSS were each 10.62 MiB. The measurement used an isolated enrollment of the build before the final permissions shortcut. It excludes other processes and can miss peaks between samples.

The host has substantially more memory than the 8 GiB reference Mac. These measurements leave the reference-machine, Windows, Linux, editor-startup, 1,000-operation catalog, whole-tree RSS, transfer-memory and recording benchmarks open.

## Release decision

**Hub is a required dependency for the Mac suite installers.** They reuse a compatible installed Hub. Canceling installation of a required Hub cancels editor installation. Standalone development builds and existing releases retain their behavior. No compatibility sunset is scheduled. The 26 scenario groups in the design require evidence on shipping variants. The current checks cover individual behaviors within those groups. The release gate remains open.

| Scope | Evidence still required for release |
|---|---|
| All platforms | Signed installer and SDK packages, pinned release dependencies, production identity and vault validation, catalog signing and recovery, install and upgrade tests, independent inbound-agent smoke tests, simultaneous restart and mixed-version testing |
| Provider accounts | Certify each provider with real test accounts, exercise session expiry and tenant selection, test ownership transfer and reconnect across restarts, verify uploads and paid adapters, end-to-end billing reconciliation and fair scheduling under load |
| Chroma | Reconcile real configuration variants, disabled and custom records, aliases, masks, old recipes and chain steps. Exercise crash recovery at every vault and journal boundary. |
| Vektor | Certify a constrained paid vector operation and the complete hostile-response matrix. Existing chat, native tracing and inbound tools stay local. |
| Audacity | Verify both storage contracts, guided provider coverage, sample-aligned multi-stem imports, rename and undo behavior, live recording stress and matched dropout measurements. |
| OVP | Exercise project switches and branch changes during import, interrupted project commits, agent pause and revocation, and licensed externally generated media on each shell. Keep approval and placement inside OVP. |
| Platform QA | The Hub source checks passed on macOS, Windows and Linux. Run native editor and installer tests on each platform. Exercise Mac distribution signing and clean installs on each supported target. Check accessibility and supported deployment versions. |

The bundled catalog does not provide live dispatch for Recraft, the historical Chroma services or paid audio services. The local font index is a small selection. Signed font pack installation and Material Symbols asset resolution are outstanding. The SDK path used here is a development override. Do not point a production editor at the debug broker.
