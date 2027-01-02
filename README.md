<img src="website/mark.png" alt="" width="92" height="92">

# Neural Creative Suite

[**Visit the website**](https://themarco.github.io/NeuralCreativeSuite/) · [Downloads](https://themarco.github.io/NeuralCreativeSuite/#downloads) · [Search all five manuals](https://themarco.github.io/NeuralCreativeSuite/#guides) · [People and projects](https://themarco.github.io/NeuralCreativeSuite/credits.html)

Neural Creative Suite brings together four open-source editors for video, images, vector art and audio. This repository is home to **Neural Hub**, the desktop app they share, and **[the suite website](website/)**, which brings their downloads, manuals and credits together in one place.

Each editor lives in its own repository. This keeps its project files, release history and upstream credits with the people who work on it.

| Editor | What you can make | Manual | Mac source with Hub |
| --- | --- | --- | --- |
| [OVP Studio](https://github.com/TheMarco/OVP-Studio) | Videos, titles and cuts | [Make your first cut](https://themarco.github.io/NeuralCreativeSuite/guides/video/manual/) | [0.10.0](https://github.com/TheMarco/OVP-Studio/tree/suite-mac-0.2.7) |
| [NeuralChroma](https://github.com/TheMarco/NeuralChroma) | Photographs and layered images | [Work with layers](https://themarco.github.io/NeuralCreativeSuite/guides/image/manual/) | [1.8.0](https://github.com/TheMarco/NeuralChroma/tree/suite-mac-0.2.7) |
| [NeuralVektor](https://github.com/TheMarco/Neural-Vektor) | Illustrations, paths and icons | [Edit a path](https://themarco.github.io/NeuralCreativeSuite/guides/vector/manual/) | [1.2.0](https://github.com/TheMarco/Neural-Vektor/tree/suite-mac-0.2.7) |
| [Audacity Studio](https://github.com/TheMarco/Audacity-Studio) | Recordings, podcasts and mixes | [Make your first mix](https://themarco.github.io/NeuralCreativeSuite/guides/audio/manual/) | [4.2.0](https://github.com/TheMarco/Audacity-Studio/tree/suite-mac-0.2.7) |

## Install the suite

**Windows and Linux** · Choose the complete 0.2.5 kit to use Neural Hub 0.2.0 build 3 with all four editors. Extract the whole archive. Open **Installer → Install Neural Hub** and then launch the editors from **Apps**. Individual editor downloads run independently.

[**Windows x64 ZIP**](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/desktop-v0.2.5/Neural-Creative-Suite-0.2.5-Windows-x64.zip) · [**Linux x86-64 tar.gz**](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/desktop-v0.2.5/Neural-Creative-Suite-0.2.5-Linux-x64.tar.gz) · [Requirements and setup](docs/Desktop%20installation.md) · [Release notes and checksums](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/desktop-v0.2.5) · [Source revisions](scripts/desktop-sources.json)

Windows requires WebView2 and the Visual C++ v14 x64 runtime. Linux targets Ubuntu 24.04 with the desktop libraries listed in the setup guide. Both installers verify signed packages. The Windows executable has no Authenticode signature.

**Mac** · Install Hub first to choose your editors or get the complete kit.

[**Download Neural Hub for Mac**](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.7/Install-Neural-Hub-0.2.0-macOS-arm64.zip) · [Complete offline kit](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.7/Neural-Creative-Suite-0.2.7-macOS-arm64.zip) · [All installers and checksums](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/v0.2.7)

**Mac suite 0.2.7 includes Neural Hub 0.2.0 build 21 and NeuralChroma Mac 1.8.0 build 1.8.5.** On a fresh install, **All users** puts the apps in **Applications → Neural Creative Suite** if you can write to Applications. Choose **Only me** to keep them in your home folder. Each account keeps its own settings and connections.

**Moving from an earlier Mac release?** Save your work and quit the suite. Download the complete Mac kit above, open **Install Neural Hub** and choose **All users → Move and Update**. Setup checks the installed editors, saves a private backup and keeps your projects and preferences in place. [View the step-by-step Mac guide.](docs/Installing%20on%20Mac.md)

The Apple silicon installers are Developer ID signed and notarized by Apple. Hub and Audacity Studio require macOS 14 or later, NeuralChroma requires 15 or later, and NeuralVektor and OVP Studio require 27 or later. Each Mac editor installer includes Hub. Quit Hub and the editors with **⌘Q** before updating. Setup asks the idle service to exit and waits for active work. Older services can take five idle minutes to close. Setup retries automatically.

## Request new media from an editor agent

Mac suite 0.2.7 adds nine shared tools to the MCP servers in OVP Studio, Audacity Studio, NeuralChroma and NeuralVektor. Update Hub and your editors together. Reconnect your agent and ask it to list the providers available for the open document. Keep sign-ins in Hub. Review costs there before starting a generation.

The [agent guide](docs/Editor%20agents.md) explains the access settings, price checks and import steps for each editor. Check provider history before retrying an uncertain result. Support depends on the provider, tool and current account permissions.

## Connect an agent to NeuralChroma Mac

Update Neural Hub to build 21 and NeuralChroma Mac to 1.8.0 build 1.8.5. Open an image and choose **Agent → Connect Agent…** in NeuralChroma. Copy the setup for your client, restart the client and click **Start Local MCP Server**. Ask “What layers are in this image?” Choose **View Only**, **Allow Editing** or **Deny** above the canvas. A client can send previews and layer names to its AI service. Only approve requests you started.

Use **Stop Server** to end access. Switching or closing the tab stops sharing. An edit already in progress can finish. Use **⌘Z** to undo and save when ready. The local server uses stdio. For external generation services, use **Manage Hub Connections…**. [Full setup instructions](https://themarco.github.io/NeuralCreativeSuite/guides/image/manual/#reference-mac-start-the-local-mcp-server)

## Neural Hub

On Mac, open the ZIP and run **Install Neural Hub**. Choose **Open Neural Hub**, then **Apps → Install** beside the editor you want. Hub starts offline. Allow it to go online to download the installer, or use **Choose Folder…** to select the complete kit’s **Installers** folder. You can open editors and check for updates from the same page.

On Windows and Linux, **Apps → Check for Updates** compares the installed apps with the signed versions in the extracted kit and, when online, the public release list. Download a newer kit and run setup to install an update. [Development kits](docs/Desktop%20testing.md) use separate profiles and signing keys.

Automatic checks run at launch and about every six hours on Windows, Linux and Mac (from Mac build 13). Use **Remind Me Tomorrow** to keep working. You decide when to install. [Read the Apps guide](https://themarco.github.io/NeuralCreativeSuite/guides/hub/#apps).

Configure a Model Context Protocol (MCP) server in one place and choose which compatible editors can use it. Each editor keeps control of its own documents. You decide whether to apply a result.

1. Open **Neural Hub → Connections** or choose **Manage Hub Connections…** from an editor’s app menu.
2. Choose **Connect…** next to a provider. For a custom server, choose **Add MCP Server** and enter its URL or select a local program.
3. For **Browser sign-in**, choose **Sign In with Browser** and approve access on the provider’s own site. Hub build 12 and later handle registration automatically. Use build 14 or later for Magnific and Suno. The advanced client ID option is for developers who registered their own app.
4. Select an editor in the sidebar to check its access. In the editor, choose **Create in Neural Hub…** to start a compatible task.

**Available since suite 0.2.4.** Choose **Dreamina** or paste an HTTPS MCP URL under **Add MCP Server**. For a custom server, review the server, sign-in service and browser address before granting access. **Remember this account** protects sign-ins using the operating system’s credential store and reconnects online. Disconnect removes the saved sign-in. Tool discovery sends no project and starts no generation.

In Mac builds through 17 and Windows and Linux build 1, quitting Hub ends all provider sessions. Sign in once after upgrading to remember a remote account. You can restart an editor while Hub stays open. Starting with Mac build 15, **Reconnect…** updates the selected entry after the server returns a new tool list. For Scenario’s manual setup, use **Key and secret**. Browser sign-in remains the simplest option.

[Hub manual](https://themarco.github.io/NeuralCreativeSuite/guides/hub/) · [Install on Mac](docs/Installing%20on%20Mac.md) · [Use Hub](docs/Using%20Neural%20Hub.md) · [Release notes](CHANGELOG.md) · [Build and verification notes](docs/HANDOFF.md)

### Connected tools in suite 0.2.5

Update Hub and your suite editors together. **Create in Neural Hub…** lists compatible tools by account, including tools from custom MCP servers. OVP Studio can receive MP4 video, images and audio. Audacity Studio receives audio, NeuralChroma receives images and NeuralVektor receives supported SVG artwork. The existing built-in tools remain available.

Choose the tool and account, review the inputs and approve **Run once**. A provider may charge for the call. Hub delivers the first compatible file for review. A tool that requires an upload, complex inputs or a separate job lookup may be available only for browsing. [Learn how to run a connected tool](docs/Using%20Neural%20Hub.md#run-a-connected-tool).

### What you can bring into each editor

| App | Supported work |
| --- | --- |
| OVP Studio | Review MP4 video, a PNG or a WAV before adding it to the selected project and cut. |
| NeuralChroma | Apply foreground swatches or open a provider image or a 512 × 512 sRGB color card in a new tab. |
| NeuralVektor | Review a simple SVG from a provider or an editable Lucide SVG or apply named colors to selected artwork. |
| Audacity Studio | Listen to provider audio or a mono 48 kHz reference tone before adding it as a track. |
| Neural Hub | Connect a provider, inspect tools, check local fonts, explore Google Design resources and control editor access. |

Hub starts offline. The Mac manager and four Mac integrations use SwiftUI. A Rust service starts on demand for the current user. Connecting a server lists its tools. Supported generators ask for approval each time. Uploads and other advanced workflows use the provider’s own interface. Account migration and charge recovery have been tested with fixtures only.

## The shared website

[GitHub Pages](https://themarco.github.io/NeuralCreativeSuite/) serves the site built from [`website/`](website/README.md). The builder combines the four editors’ documentation with the [Hub guide](docs/NeuralHubHelp.html), then indexes all five manuals for search. The same site works offline in the Mac kit. The [Pages workflow](.github/workflows/website.yml) publishes only the generated site. It does not publish app installers.

### Ask in any editor

Open **Help → Ask…** in any editor. Ask searches the local manual and walkthroughs, even when you’re offline. Try “How do I draw curves?” or “How do I do a gradient?” in NeuralVektor, “How do I rotate an image?” in NeuralChroma, “How do I fade out?” in Audacity Studio or “How do I do color grading?” in OVP Studio.

Choose **Show me** on a walkthrough to find the controls while you make the changes. If a step doesn’t work, choose **Stuck?** or ask “That didn’t work” from **Ask about this**. Questions outside the walkthroughs can open a relevant manual passage instead.

For an optional reading highlight, open **Neural Hub → Local AI**. Review the [separate model terms](licenses/help/README.md) and install Liquid AI LFM3-1.7B once. Enable **Use local AI** in each editor you choose. The model selects from the current answer and can be wrong. [Setup and removal](docs/Using%20Neural%20Hub.md) · [Shared help architecture and tests](docs/Shared%20Help.md) · [Combined verification checklist](docs/HANDOFF.md#how-to-verify-the-combined-build)

## Standing on the shoulders of giants

[Media component notices](licenses/media/Notices.txt) cover the additional audio, image and SVG libraries. The downloads include Symphonia source in the media notices folder.

I built this suite on work that people have shared over decades. Thank you to the GIMP, Inkscape and Audacity communities, the developers of the media and graphics libraries, and everyone who translated a menu, wrote a guide, reported a bug or shared an editing idea. [Meet the people and projects behind the suite](https://themarco.github.io/NeuralCreativeSuite/credits.html).

— [Marco van Hylckama Vlieg](https://ai-created.com/), AI & Design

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
scripts/build-macos.sh
scripts/check-intake-macos.sh
"$NEURAL_HUB_MAC_DIR/Neural Hub.app/Contents/MacOS/neural-manager"
```

For an editor build, run `scripts/sdk.sh` and export `NEURAL_HUB_SDK="$PWD/target/sdk"` before running the editor's build script. The SwiftUI app menu uses `HubConnectionCommands(manual: .chroma)` in its `.commands` block. The complete Mac kit includes all five manuals in Hub. Open an editor’s Help menu or choose **Neural Hub Help** for setup. The [handoff](docs/HANDOFF.md) covers all four editor builds.

### Test an editor agent with a connected tool

The [Mac agent guide](docs/Editor%20agents.md) covers the nine shared MCP calls, provider workflows, plan review, diagnostics and recovery. All four editors use the [same approval policy](docs/Editor%20agents.md#which-steps-need-approval). Recognized lookups on trusted servers run automatically. Possible charges or changes require review. The standard intake test checks all four enrolled SDK receivers. Run `scripts/check-intake-macos.sh --suite ..` with matching editor checkouts and local runtimes to verify edits and exports as well.

### Build local installers

Each integrated editor installer includes the same Hub payload. The first editor installs Hub if needed. Later installers verify and reuse it. Canceling setup or failing verification prevents a new editor from being installed. The installers require no network, sign-in or administrator access. Keep them in the same folder so Hub can find all four editors.

For a complete four-editor kit, [build all five manuals](docs/HANDOFF.md#rebuild-the-mac-suite) first and set `NEURAL_SUITE_GUIDES` before building the manager. A standalone Hub build can use its bundled quick start alone. Use this command after building the Mac manager above. Leave out `--editor` for just the standalone Hub installer, add `--editor "/path/to/NeuralVektor.app"` for one linked editor, or use `--editors "/path/to/Editors"` for all four.

```sh
python3 scripts/package-installers-macos.py --hub "$NEURAL_HUB_MAC_DIR/Neural Hub.app" \
  --output "$PWD/target/Installers"
scripts/check-installers-macos.sh "$PWD/target/Installers"
```

Only use a new output directory. The package builder creates local, ad hoc signed apps and a compatibility manifest. The kit includes the setup guides, any offline manuals supplied to the Hub build and a `Help Source` folder with the exact llama.cpp archive, helper source, build files and notices. Keep these with the installers. No model weights ship in the kit. Add `--archives` to also create ZIPs with SHA-256 checksums. These locally built Mac installers stay on your machine. Windows and Linux use a [separate release process](docs/Releasing%20on%20Windows%20and%20Linux.md).

## Structure

- `website/` contains the suite homepage, shared manual templates, search, acknowledgments and the site builder. See [Building the website](website/README.md).
- `apps/macos` holds the native Mac manager. `apps/manager` holds the Tauri desktop manager for Windows and Linux.
- `apps/hubd` handles peer identification, one broker per profile, bounded dispatch and streaming.
- `crates/hub-core` contains the catalog, grants, SQLite journal, media leases, MCP discovery, provider sign-in, Google adapter and migration primitives.
- `crates/hub-client` provides native IPC, offer validation, inventory and C bindings. `bindings` contains Swift and Rust integration code.
- `catalog`, `fixtures` and `tools/catalog` hold bundled assets, redacted examples and deterministic catalog extraction. See the [Lucide notice](catalog/LICENSE-lucide).
- `xtask` checks generated schemas, catalog parity, formatting, lints, tests and the temporary-profile demo.

Development builds have a separate profile and replaceable local registry. Use the [Mac release procedure](docs/Releasing%20on%20Mac.md) for signed registrations, notarized installers and published update records. Provider certification and production account migration are separate work.
