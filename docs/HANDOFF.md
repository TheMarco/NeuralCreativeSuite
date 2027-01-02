# Neural Creative Suite engineering notes

**Windows and Linux suite 0.2.5 · Hub 0.2.0 build 3**

The public x64 kits use the Tauri manager, per-user signed packages, and a desktop release list. See [setup](Desktop%20installation.md), [publishing and native acceptance](Releasing%20on%20Windows%20and%20Linux.md), and [the source pins](../scripts/desktop-sources.json). The Mac release has a separate installer and build number. Earlier test results below describe their respective snapshots.

**Mac suite 0.2.6 · Hub 0.2.0 build 20**

The Apple silicon apps use native SwiftUI and a local Rust broker. Editors keep their existing bundle identifiers and can share preferences with previously installed copies. Use project backups when switching versions. The [public Mac release](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/v0.2.6) uses a separate signed registry and profile from local development builds.

## Provider tools in suite 0.2.5

The broker reads each connected directory and checks its actions against the requesting editor’s allowed formats. A call needs an open request, editor permission, a current tool and account, and one approval. The editor receives a checked file. Test discovery, revocation and output validation with the Hub core tests. Run the Mac intake check with the local MCP fixture and the Chromium manager check to exercise delivery and cancellation without a paid service.

## Website, manuals and interactive help

The [suite website](https://themarco.github.io/NeuralCreativeSuite/) and Neural Hub share this repository. The editor sources remain in the four repositories below. [The build manifest](../website/sources.json) pins the documentation and credits to the editor revisions used for this set of Mac builds. See [the website build instructions](../website/README.md) for the portable export.

Every Mac installer includes the five searchable manuals, Apps, Connections, Local AI and contextual Ask. GitHub Releases hosts the signed and stapled downloads. GitHub Pages publishes the site and [signed records for updates](../website/macos-updates.json). See [Releasing on Mac](Releasing%20on%20Mac.md) for the two notarization steps, signing key and archive checks.

### How to verify the combined build

Use a single set of installers built from the integrated revisions. The existing installation check exercises each editor as the first install, then all four in the same profile. It also checks cancellation, registration, reuse and recovery. This simulates fresh folders on the development Mac. Repeat on a clean Mac without development tools or prior app support files before release.

1. Start with **Install Neural Hub**. Install an editor from **Apps**. Confirm its version and open it. Switch to a newer kit, check for updates, cancel an update, then complete it and verify the project still opens. In a separate clean account, install any editor first. Cancel the required Hub install and verify neither app was installed. Try again and accept. Install the other three and verify all four open the same Hub.
2. Connect a provider once, run an applicable operation from each supported editor, quit and relaunch, then disconnect it. Check the other editors reflect both changes. Verify existing projects and account settings survive an upgrade.
3. Disconnect the network. Open each editor’s own manual and Hub Help from its Help menu. Search and switch guides. Confirm the editors still open and save a small project with no model installed.
4. Open Ask with no model in each editor. Install one optional model in Hub after reviewing its terms. Confirm that all four editors reuse the same files, each gives help for the active editor and requests no second download. Test an interrupted download and retry. Remove the model from Hub and repeat the offline manual checks.

Run [the real-model client test](Shared%20Help.md#build-and-test-the-optional-helper) in a disposable profile with all four editor checkouts. It uses an existing file and makes no network requests. Live download interruption and an independent clean Mac still need hands-on checks. Current connections last for the Hub session, so account reuse across a Hub restart also remains open.

### Apps and Local AI

Build 10 adds step-specific troubleshooting and direct navigation to the guided Help. Ask each editor for a task, try **Stuck?**, ask “That didn’t work”, then return to the guide. Try once before enabling local AI. The walkthrough and its recovery tips should already work offline.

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

**Upgrading to build 8.** Two development builds of Hub 0.2.0 used the number 7. Only the shared help build had a registered model helper. Setup upgraded both variants and the earlier build 6 in temporary profiles. The upgrade from the three-role build preserved all four editor registrations. To repeat the older two-role check, set `NEURAL_HUB_PRE_HELP_APP` to the path of a signed build 6 or 7 without the helper before running `scripts/check-installers-macos.sh`. The check copies that app into a temporary folder. It first verifies refusal without enrollment, then registers the copy and checks the upgrade.

**Upgrade results.** In a temporary Mac profile, the build 7 manager recognized all five setup packages from build 9. Selecting any editor first brought up the Hub upgrade. Canceling preserved the two Hub entries and the four editor registrations. Running the new installer preserved the installer folder, kept those editors and registered the model helper. All four editors in this kit had new executables under their existing version numbers. Choosing **Reinstall** in Apps replaced them. On relaunch, the seven executable registrations matched and no updates were offered.

**Shared help results.** The help integration tested offline walkthroughs, one shared model file, per-editor enablement and fallback after removing the model. Work on answer quality continues separately. The installer and routing tests on this branch exercise the update path and the manager’s UI. They do not download model weights. Production account persistence and full migration checks remain open. Current provider sessions end when Hub quits.

## Sources and build identity

Hub, its client and the Swift module are version 0.2.0. The wire version is 1.0 and the database is version 2. Each stable registration binds a role, suite-relative path, hash, SDK build and signing identifier. The table records the historical bases for integration. [sources.json](../website/sources.json) records the exact editor commits.

| Product | Development bundle ID | Base revision |
|---|---|---|
| Neural Hub 0.2.0 | `studio.neural.hub.development` | This repository |
| [NeuralChroma Mac 1.8.0](https://github.com/TheMarco/NeuralChroma/tree/codex/neural-hub) | `org.neuralchroma.studio.swiftui` | `537057331dca` |
| [NeuralVektor 1.2.0](https://github.com/TheMarco/Neural-Vektor/tree/codex/neural-hub) | `com.aianddesign.neuralvektor` | `ce78b1332184` |
| [Audacity Studio 4.2.0](https://github.com/TheMarco/Audacity-Studio/tree/codex/neural-hub) | `org.audacityteam.audacity-studio` | `ab18e7d905f4` |
| [OVP Studio 0.10.0](https://github.com/TheMarco/OVP-Studio/tree/codex/neural-hub) | `org.ovp.studio.macos` | `790c826bb511` |

For local agent support, use the pinned [NeuralChroma Mac 0.2.6 source](https://github.com/TheMarco/NeuralChroma/tree/suite-mac-0.2.6) from the suite manifest. It contains the native shell, the shared SDK integration and the build hooks. The [early patch](chroma-macos.patch) only documents the first integration and should be skipped when building from the branch. The optional reading model now runs only in Hub. Editor-specific walkthroughs and offline search still run in the editor. The Windows and Linux sources follow the editor versions above except for Audacity Studio Desktop, which uses 0.6.0. The public downloads remain on the previous releases.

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

Mac build 17 introduces a shared installation at `/Applications/Neural Creative Suite`. Its public receipt contains only signed application records. The SDK chooses the root using the running executable. Each login retains a private service and profile. The personal choice still uses `~/Applications/Neural Creative Suite`. A move from that folder requires matching installers for all the editors present. Setup rechecks the source before committing, then archives the old suite privately.

A launch lease on the executable protects apps in other login sessions. A shared service also holds a read lease across accounts. Setup takes a short-lived update request lock. When the last connection closes and there are no jobs or help tasks, the service exits. Pre-17 services use their existing five-minute idle timeout. Setup retries automatically. See [Mac release checks](Releasing%20on%20Mac.md).

### Managing apps from Hub

Setup remembers a local installer folder in the current profile. **Apps** reads that folder and the enrolled identities. Keep the original installer names. A moved folder can be selected again with **Change Folder…**.

At launch, when going online, every six hours while open, or on **Check for Updates**, the Mac manager can ask the broker for at most 32 KiB from the fixed [update list](../website/macos-updates.json). Online checks and downloads respect Offline Mode. Only the manager can request a download. The stable broker checks the publisher’s signature, constructs a fixed GitHub path, permits only the GitHub release asset redirect and verifies the size and SHA-256. The manager verifies the staged archive, the Developer ID requirement, Gatekeeper and the selected product before installation.

Hub 0.2.0 build 7 can list later kits that keep the same installer format and add the shared model runtime from build 9. Apps hands these updates to the new standalone Hub installer. The current installation engine refuses to unpack unfamiliar components. Earlier build 8 lacks the Apps view, so it is excluded from this upgrade path.

For isolated tests set `NEURAL_HUB_DEV_ROOT` to a new private absolute directory before launching the manager and installer. Setup will use an Applications subfolder there. Never put this environment variable in the global login environment.

Only development builds honor the profile override or accept development packages. Distribution packages require an Apple Developer ID signature and publisher-signed role records for the stable profile.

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

### Remembered sign-ins in suite 0.2.4

Only the authenticated Hub manager can request a remembered connection. A signed broker stores a random encryption key in macOS Keychain, Windows Credential Manager or Linux Secret Service. The local database holds a separate encrypted record for each saved account. Debug builds cannot use the shipping credential store. Use an isolated, enrolled test kit to check saving and relaunch on each OS. An unavailable store must fall back to session-only access for a new connection. Confirm that local addresses and programs never reconnect automatically.

Verify the Dreamina preset and a pasted HTTPS endpoint. Compare the advertised destination, issuer, browser origin and scopes before approving. Check startup online and offline, access expiry with and without a refresh token, a network failure during renewal, disconnect, and replacement with Remember off. For a disposable test account, confirm a missing key can be recovered through the explicit removal dialog. Never delete a user’s keychain or live records for testing.

### Live provider record

Before shipping provider changes, run these checks from the Hub checkout. The first runs the real callback listener, authenticated requests against local fixtures, pagination and reconnect tests. The second launches an isolated broker with a local speech and custom program fixture. The third contacts public endpoints only, without a browser, account or provider action. A mandatory login is a successful discovery check only.

```sh
cargo test --locked -p hub-core --lib mcp::
cargo xtask demo
cargo test --locked -p hub-core --lib public_provider_checks -- --ignored --nocapture
```

On 1 January 2027 these checks covered the provider changes through build 15. Eleven browser profiles had working metadata and automatic client setup. The synthetic checks exercise Hub’s handling of responses. Only a consenting account holder can verify a provider’s real grant.

| Connection | Observed evidence | Remaining check |
|---|---|---|
| Magnific and Suno | The installed Mac build 14 listed 334 Magnific tools and 42 Suno tools with user-approved accounts. Both grant shapes have regression tests. | Repeat when grants change. Tool counts can vary. |
| Google Design and Hugging Face Spaces | Public discovery listed 5 and 3 tools respectively. | Test Hugging Face account sign-in separately. |
| Scenario and ElevenLabs | The installed Mac Hub showed 33 and 292 tools respectively on builds 13 and 14. Build 15 cleared both masked Scenario fields on switching methods. | Test Scenario’s separate key and secret path with a valid pair if available. |
| Hedra | The installed Mac build 14 listed 23 tools. Hedra and Suno requested sign-in again within about 19 minutes in one session. | Recheck expiry with a longer session. This is not a fixed lifetime. |
| fal.ai, Replicate, Higgsfield, Black Forest Labs and Recraft | OAuth discovery and a sign-in challenge. The Replicate event stream was also exercised with a loopback fixture. | Account holder sign-in and tool listing. |
| Local speech server and ComfyUI | Isolated program and HTTP fixtures. | Test with the actual executable or bridge being distributed. |

For remaining account checks, a tester with their own account opens **Connections → Connect**, leaves the advanced client option off and approves the provider’s page. Confirm that **Manage** lists named tools, refresh the list, disconnect and verify the entry disappears. For an expired sign-in choose **Reconnect** and check there is still only one entry with the same name. Verify a second account is unchanged. Record only the build, platform, date, provider, stage and result. A sign-in page alone does not verify access. Never collect tokens, authorization URLs, callback codes, project files or account identifiers. No paid tool needs to run.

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

## Scope of this release

**Hub is required for the four Mac suite installers.** Each reuses a compatible Hub. Canceling the installation of a required Hub cancels the editor installation. Standalone builds outside the suite retain their own behavior. The following table tracks additional design scenarios and portability work.

| Scope | Additional coverage and future work |
|---|---|
| All platforms | Extend platform signing and installation beyond Mac, verify vault migration, test mixed-version restarts, catalog recovery and independent inbound-agent connections. |
| Provider accounts | Certify each provider with real test accounts, exercise session expiry and tenant selection, test ownership transfer and reconnect across restarts, verify uploads and paid adapters, end-to-end billing reconciliation and fair scheduling under load |
| Chroma | Reconcile real configuration variants, disabled and custom records, aliases, masks, old recipes and chain steps. Exercise crash recovery at every vault and journal boundary. |
| Vektor | Certify a constrained paid vector operation and the complete hostile-response matrix. Existing chat, native tracing and inbound tools stay local. |
| Audacity | Verify both storage contracts, guided provider coverage, sample-aligned multi-stem imports, rename and undo behavior, live recording stress and matched dropout measurements. |
| OVP | Exercise project switches and branch changes during import, interrupted project commits, agent pause and revocation, and licensed externally generated media on each shell. Keep approval and placement inside OVP. |
| Platform QA | Run the clean install and upgrade checks on the remaining supported Mac versions and test native Windows and Linux integrations. Check accessibility and deployment targets. |

The bundled catalog does not provide live dispatch for Recraft, the historical Chroma services or paid audio services. The local font index is a small selection. Signed font pack installation and Material Symbols asset resolution are outstanding. The release SDK is compiled separately from the debug SDK. Keep their profiles and registrations separate.
