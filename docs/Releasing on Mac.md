# Shipping Neural Creative Suite on Mac

The public Apple silicon release lives in [TheMarco/NeuralCreativeSuite](https://github.com/TheMarco/NeuralCreativeSuite/releases). The website and Hub sources live here. Each editor has its own source repository, with the matching revision in [sources.json](../website/sources.json). Keep platform-specific tags and other public downloads intact when shipping the Mac suite.

## Requirements

Use an Apple silicon Mac with Xcode, the pinned Rust toolchain, Python 3.11+, CMake, Ninja and the four editor build environments. The signing Mac needs the suite's Developer ID Application identity, an Apple notarytool Keychain profile and the existing registration signing key. Never copy a private signing key into source, installer payloads, CI logs or a user's registration.

The signed release helper reads an Ed25519 key from the login Keychain. It signs a domain-separated record for each approved executable and, separately, for each final ZIP. The public key in `apps/installer/Package.swift` must match. The SDK build passes that same public key and the Apple team ID to Cargo. The release command stops on a mismatch. Never initialize a different key to get past a failed lookup. Rotation needs a coordinated trust update.

## Prepare inputs

Use a clean work directory per release. Set `NEURAL_RELEASE_WORK` to that directory and `SUITE_INPUTS` to a separate folder containing the four editor repositories checked out at their pinned revisions. By default the work directory is `target/public-mac-0.2.7` under this repository. Set `NOTARY_PROFILE` to an existing notarytool Keychain profile name.

1. Build the four native runtimes using their own locked dependencies and the [Mac build notes](HANDOFF.md#rebuild-the-mac-suite). Put the four complete, locally signed editor bundles in `$NEURAL_RELEASE_WORK/RuntimeBases`. Use matching engine builds, icons, licenses and deployment targets. The release script makes its own copies and omits Vektor's optional Inkscape converter.
2. Build OVP Studio's site in its checkout with `python3 website/build.py`. Regenerate the other editor manuals in their repositories if needed.
3. Build the offline manuals from the suite repository. The embedded site links to the published checksums. It cannot contain the hashes of archives that contain the site itself.

```sh
export SUITE_OUT="$NEURAL_RELEASE_WORK/Manuals"
SUITE_EMBEDDED=1 python3 website/build.py
python3 website/verify.py
```

Confirm the app and installer version numbers, build numbers, deployment floors, signed key pin and the release tag before starting. Use a new build number for changed executables. For the next version, update the suite version and asset links in the release script, shell bundle metadata, website builder, site templates and download tests together.

### Editor agent tools in suite 0.2.7

Verify the four previous signed and stapled runtime bundles and stage them under Products/Editors. Rebuild the SDK, Hub and all four editor clients. The Vektor build also refreshes its JavaScript bridge and tool schema. Rebuild the embedded manuals and reissue all five installers. Verify the agents against the local provider replay before publishing. Keep the Windows and Linux channel on 0.2.5.

### NeuralChroma local MCP in suite 0.2.6

Stage the verified 0.2.5 editor bundles in Products/Editors. Regenerate the embedded manuals, run `sdk`, skip `prepare` and run `build hub chroma`. Hub build 20 and NeuralChroma build 1.8.4 change. Keep the three other editor binaries and their 0.2.5 source tags. Verify the signed stdio handshake, 14 tools, per-tab consent and stale edit handling. Reissue all five installers and verify upgrades from build 19.

### Provider tools in suite 0.2.5

Use Hub build 19, Audacity Studio and OVP Studio build 18, NeuralChroma build 1.8.3 and the unchanged NeuralVektor build 14. Verify the previous signed editor payloads, stage them in Products/Editors and rebuild the three changed editors and Hub against the distribution SDK. Reissue all five installers together.

### Hub update in suite 0.2.4

Keep the four signed editor applications and source tags from suite 0.2.3. Verify each archived installer checksum, signature and Apple ticket before staging its editor in `$NEURAL_RELEASE_WORK/Products/Editors`. Rebuild the embedded manuals, run `sdk`, skip `prepare` and run `build hub` for build 18. Notarize the new Hub and regenerate all five installers. Verify the unchanged editor identities and test the signed installation before publication. The Windows and Linux kits have separate build numbers and signatures.

### Shared installation in suite 0.2.3

Rebuild the five Mac front ends with the same SDK and launch lease. The source pins match the 0.2.2 Mac editors. This release uses Hub build 17, OVP Studio build 17, Audacity Studio build 17, NeuralVektor build 14 and NeuralChroma build 1.8.2. When reusing the verified signed 0.2.2 runtime dependencies, check each previous executable against its signed installer, validate the Apple tickets, copy the four editor bundles into the new Products/Editors staging tree, skip preparation and rebuild all five apps. Keep the previous release intact.

Test the personal installer, a fresh shared install, and a move using all four personal editors. Include a missing editor, another Mac account holding an app open, an idle pre-17 broker, a busy service, an interrupted setup and a download that macOS marked as coming from the internet. Verify a Finder launch uses the registered path and that other accounts get separate settings. Confirm both desktop download URLs and the signed Windows and Linux update list remain unchanged.

### Hub update in suite 0.2.2

Verify the 0.2.1 checksums and signed editor identities, then stage those same four applications in `$NEURAL_RELEASE_WORK/Products/Editors`. Regenerate the embedded manuals with the 0.2.2 links. Run `sdk`, skip `prepare` and run `build hub` for build 16. Run all subsequent steps for the entire set. This updates Hub in every installer without changing the editor binaries. The editor source tags point at the same four commits as 0.2.1.

### Help update in suite 0.2.1

The editors link the help library at build time. This patch updates NeuralVektor, NeuralChroma and Audacity Studio. Hub 0.2.0 build 11 and OVP Studio 0.10.0 build 16 are unchanged, so existing installations can update the three editors independently.

For this patch, stage verified copies of the previous signed Products in the new work directory, keeping nested engine dependencies intact. Run the SDK build, skip the clean runtime preparation, and build only `vektor chroma audacity`. Generate the offline manuals as above. The complete kit includes those updated manuals, while the unchanged Hub keeps its original embedded copy. Run all notarization, packaging and verification stages on the complete set. Use the normal clean workflow below for releases replacing runtimes or Hub.

## Build, sign and notarize

Set `NOTARY_PROFILE` to your stored notarytool profile name or pass `--keychain-profile NAME` to each notarization step. The commands never need the Apple account password as an argument.

```sh
./scripts/mac-release.py sdk
./scripts/mac-release.py prepare
./scripts/mac-release.py build
./scripts/mac-release.py notarize-apps
./scripts/mac-release.py package
./scripts/mac-release.py notarize-installers
./scripts/mac-release.py verify
./scripts/mac-release.py archive
```

- The SDK command compiles the stable service, SDK, signing helper and isolated installation checker. Preparation signs the nested libraries, frameworks and workers and exercises the audio and vector workers. The build step links the SwiftUI editors, rebuilds OVP's native components and seals the applications.
- The first Apple submission covers the actual apps. Only after acceptance, stapling and Gatekeeper assessment can the release signer approve the role digests. The five SwiftUI installers embed those registered payloads. The second submission covers the outer installers.
- The script retains submission IDs and logs in `Notary`. After an interrupted wait, rerun the relevant notarization step on the same inputs. If Apple rejects a submission, inspect its log, correct the issue and submit a fresh build. Never publish a rejected or unstapled bundle.
- Run the verification step against the exact installers. The checker uses temporary home folders, verifies first installs and rollback, and runs the signed manager against the installed broker. The archive step tests the extracted full kit and confirms the individual installer signatures and tickets.
- Every single installer archive includes the helper's corresponding source and notices alongside the app. The separate model weights are never part of the release.

## Publish and verify

1. Tag the editor source commits with the suite Mac source tag and make them reachable on GitHub. Keep the original editor release workflows separate. Compare `website/sources.json` to those commits.
2. Stage the six ZIP files and `SHA256SUMS` from `Archives` on a GitHub draft. Compare the six GitHub asset digests with the local file and verify that the correct tag points to the release commit.
3. Copy the generated `macos-updates.json` into `website/`. Build the public site without `SUITE_EMBEDDED`, run the website checks and verify all links. Make the GitHub release public before switching the public site to its downloads.
4. Fetch the public assets without a GitHub login. Check their sizes, SHA-256 and stapled Developer ID signatures. Confirm the public Pages index matches the signed records. Test **Apps → Install** and **Check for Updates** from a fresh account.

After Pages is live, exercise all five signed downloads through the broker using the public key from the SDK step. This test uses a temporary profile. It verifies the signed sizes and hashes and closes each transfer without installing the apps.

```sh
HUB_RELEASE_KEY="$(cat "$NEURAL_RELEASE_WORK/public-key.hex")" cargo test --locked -p hub-core real_mac_downloads -- --ignored --nocapture
```

## Trust and recovery

The private profile is `~/Library/Application Support/NeuralHub`. Its registration selects a subset of publisher-signed roles. The release broker and SDK verify the fixed suite-relative paths under the selected installation root, pinned digests and signing identifiers for both sides of a connection. Directly editing the JSON cannot authorize another executable. The standalone Hub installer can enroll the manager, broker and help runtime. Each editor installer reuses those roles and adds its own.

The shared root is `/Applications/Neural Creative Suite`. Its read-only `.neural-enrollment.json` contains signed role records. The personal root is `~/Applications/Neural Creative Suite` and uses the registration in the account profile. Never mix the two roots in one registration. The running executable selects the root. Setup verifies the signed payload and asks Gatekeeper to assess each staged app before the switch. A temporary launch path is rejected.

To check a shared copy without accessing a provider, run the following command. For a personal installation, prefix the path with `$HOME`.

```sh
"/Applications/Neural Creative Suite/Neural Hub.app/Contents/MacOS/neural-manager" --verify-installation
```

If setup identifies a conflicting development build, quit it and move that copy aside in Finder before retrying. Keep project files and backups. Do not modify receipts or disable Gatekeeper to make a failed installation run.
