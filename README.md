# Neural Hub

Neural Hub is the shared desktop companion in **Neural Creative Suite** for NeuralChroma, Neural Vektor, Audacity Studio and OVP Studio. The Mac manager and all four Mac integrations use SwiftUI. A Rust broker runs on demand under the current user. The editor owns each document, preview and edit.

**Source preview · 0.2.0**

This repository contains development source. There are no public installers yet. Existing editor releases continue to work independently.

[Preview notes](CHANGELOG.md) · [Install the Mac pilot](docs/Installing%20on%20Mac.md) · [Use Hub](docs/Using%20Neural%20Hub.md) · [Build, checks and release gaps](docs/HANDOFF.md)

**Shared help in the development build.** Editors search their own versioned manuals offline. **Local AI** in Hub manages one optional 1.1 GB LiquidAI LFM3-1.7B installation. Each editor can ask the model to highlight a passage only after you enable it there. [Setup and privacy](docs/Using%20Neural%20Hub.md#find-the-right-step-with-local-ai) · [Model terms and runtime source](licenses/help/README.md) · [How to add editor help](docs/Shared%20Help.md)

In any linked Mac editor, choose **Manage Hub Connections…** from the app menu next to the Apple logo. Or open **Neural Hub → Connections** to see all 14 providers. Choose **Connect…** beside a provider or **Add MCP Server** for a custom URL or an installed program. The Mac app asks before enabling the network. A successful check lists the tools that the server returned.

To make something for a project, start with **Create in Neural Hub…** in the editor. Hub filters the choices to compatible operations. Review and apply the result in the originating editor. **Discover** groups services by task and keeps standalone previews separate.

| Where | Available in this build |
|---|---|
| Vektor | Editable Lucide SVG proposals and named color roles for selected artwork |
| Chroma | Foreground swatches and a 512 × 512 sRGB card in a new tab |
| Audacity | Mono reference tones at 48 kHz with review before adding a track |
| OVP | Approved PNG or WAV intake on the captured project and cut, including explicit handoffs |
| Manager | Provider setup and directory inspection, offline previews, Mac font availability, Google Design lookups after disclosure, per-editor access, delivery status and a reviewable diagnostic export |

The pilot starts offline. The SwiftUI manager supports session-only sign-in, keys and local program review. The existing editor clients and accounts stay in place. Inspecting a server does not authorize generation. Only the operations listed above can dispatch through Hub. Credential migration and charge recovery use isolated fixtures.

## Run the checks

Use rustup with the pinned toolchain and Node 22.23.4. The commands below run from this repository. The demo uses local fixtures and separate native processes.

```sh
npm ci --ignore-scripts --prefix tools/catalog
cargo xtask verify
python3 scripts/audit.py
```

Run `cargo xtask demo` separately to see the offline broker demonstration. It is already included in verification. Use `cargo xtask generate` after changing the offer contract.

## Build on Mac

Use the Xcode command line tools, CMake 3.24 or newer and Ninja. The following example creates an isolated manager with no enrolled editors. The standard build needs only this checkout.

```sh
export NEURAL_HUB_DEV_ROOT="$(mktemp -d)"
export NEURAL_HUB_MAC_DIR="$PWD/target/standalone"
scripts/pilot-macos.sh
scripts/check-intake-macos.sh
"$NEURAL_HUB_MAC_DIR/Neural Hub.app/Contents/MacOS/neural-manager"
```

For an editor build, run `scripts/sdk.sh` and export `NEURAL_HUB_SDK="$PWD/target/sdk"` before running the editor's build script. The SwiftUI app menu uses `HubConnectionCommands()` in its `.commands` block. The [handoff](docs/HANDOFF.md) covers all four editor builds.

### Build local installers

Each integrated editor installer includes the same Hub payload. The first editor installs Hub if needed. Later installers verify and reuse it. Canceling setup or failing verification prevents a new editor from being installed. The installers require no network, sign-in or administrator access.

Use this command after building the Mac manager above. Leave out `--editor` for just the standalone Hub installer, add `--editor "/path/to/NeuralVektor.app"` for one linked editor, or use `--editors "/path/to/Editors"` for all four.

```sh
python3 scripts/package-installers-macos.py --hub "$NEURAL_HUB_MAC_DIR/Neural Hub.app" \
  --output "$PWD/target/Installers"
scripts/check-installers-macos.sh "$PWD/target/Installers"
```

Only use a new output directory. The package builder creates local, ad hoc signed preview apps and a compatibility manifest. Add `--archives` to also create ZIPs with SHA-256 checksums. No workflow uploads installers. Windows and Linux builds do not yet include this installer.

## Structure

- `apps/macos` holds the native Mac manager. `apps/manager` holds the Tauri desktop manager for Windows and Linux.
- `apps/hubd` handles peer identification, one broker per profile, bounded dispatch and streaming.
- `crates/hub-core` contains the catalog, grants, SQLite journal, media leases, MCP discovery, provider sign-in, Google adapter and migration primitives.
- `crates/hub-client` provides native IPC, offer validation, inventory and C bindings. `bindings` contains Swift and Rust integration code.
- `catalog`, `fixtures` and `tools/catalog` hold bundled assets, redacted examples and deterministic catalog extraction. See the [Lucide notice](catalog/LICENSE-lucide).
- `xtask` checks generated schemas, catalog parity, formatting, lints, tests and the temporary-profile demo.

The development registry is local and replaceable by its user. Keep real secrets out of it. Signed distribution, provider certification and production account migration remain release gates.
