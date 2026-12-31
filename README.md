# Neural Hub

Neural Hub is a shared desktop companion for NeuralChroma, Neural Vektor, Audacity Studio and OVP Studio. The Mac manager and all four Mac integrations use SwiftUI. A Rust broker runs on demand under the current user. The editor owns each document, preview and edit.

**Source preview · 0.1.0**

This repository contains development source. There are no public installers yet. Existing editor releases continue to work independently.

[Try it on Mac](docs/Using%20Neural%20Hub.md) · [Build, checks and release gaps](docs/HANDOFF.md)

Open **Neural Hub → Connections** to see all 14 providers. Choose **Connect…** beside a provider or **Add MCP Server** for a custom URL or an installed program. The Mac app asks before enabling the network. A successful check lists the tools that the server returned.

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

Use the Xcode command line tools. The following example creates an isolated manager with no enrolled editors. The standard build needs only this checkout.

```sh
export NEURAL_HUB_DEV_ROOT="$(mktemp -d)"
export NEURAL_HUB_MAC_DIR="$PWD/target/standalone"
scripts/pilot-macos.sh
scripts/check-intake-macos.sh
"$NEURAL_HUB_MAC_DIR/Neural Hub.app/Contents/MacOS/neural-manager"
```

For an editor build, run `scripts/sdk.sh` and export `NEURAL_HUB_SDK="$PWD/target/sdk"` before running the editor's build script. The [handoff](docs/HANDOFF.md) includes the optional four-editor assembly command and registration instructions. Rebuilding replaces executable digests. Re-register the complete set together.

## Structure

- `apps/macos` holds the native Mac manager. `apps/manager` holds the Tauri desktop manager for Windows and Linux.
- `apps/hubd` handles peer identification, one broker per profile, bounded dispatch and streaming.
- `crates/hub-core` contains the catalog, grants, SQLite journal, media leases, MCP discovery, provider sign-in, Google adapter and migration primitives.
- `crates/hub-client` provides native IPC, offer validation, inventory and C bindings. `bindings` contains Swift and Rust integration code.
- `catalog`, `fixtures` and `tools/catalog` hold bundled assets, redacted examples and deterministic catalog extraction. See the [Lucide notice](catalog/LICENSE-lucide).
- `xtask` checks generated schemas, catalog parity, formatting, lints, tests and the temporary-profile demo.

The development registry is local and replaceable by its user. Keep real secrets out of it. Signed distribution, provider certification and production account migration remain release gates.
