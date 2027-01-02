# Neural Hub changes

## Mac suite 0.2.7 · Connected tools in all four editors

Update Neural Hub 0.2.0 build 21 together with OVP Studio 0.10.0 build 19, Audacity Studio 4.2.0 build 19, NeuralChroma 1.8.0 build 1.8.5 and NeuralVektor 1.2.0 build 15. Windows and Linux remain on suite 0.2.5.

- Ask an editor agent to find connected tools, request media, check progress and receive a validated file. The agent works in the current document. Provider credentials stay in Hub.
- Review paid work in Hub. Recognized lookups on trusted services run automatically. Compare estimated costs before approving one Dreamina video or a plan. Check provider history before retrying a lost result.
- Reconnect a saved account to update its permissions without deleting it. The experimental ElevenLabs sound effect workflow needs Flows access. Provider availability, permissions and pricing formats can change.
- OVP Studio automatically imports verified results for Trusted and Autonomous agents. Supervised agents still use review. Importing does not change the timeline.

## Mac suite 0.2.6 · Connect Agent in NeuralChroma

NeuralChroma Mac 1.8.0 build 1.8.4 adds **Agent → Connect Agent…**, with setup for Codex CLI, Claude Code and other stdio MCP clients. Share one open tab with view or edit permission. Inspect layers, preview the canvas, add text and shapes, adjust layers, crop, rotate and flip. The editor rejects stale edits. Use ordinary Undo to reverse one. Switching tabs ends sharing.

Neural Hub 0.2.0 build 20 includes the updated help and installer information. Update both apps. The other three Mac editors keep their existing builds. Windows and Linux stay on suite 0.2.5.

## Suite 0.2.5 · Connected media tools

Hub 0.2.0 build 19 on Mac and build 3 on Windows and Linux. Update Hub and your suite editors together. Existing standalone releases and projects are unchanged.

- See supported tools for each editor, including compatible tools from custom servers. Choose the account and review the values before approving each generation.
- Receive MP4 video, images and audio in OVP Studio, audio in Audacity Studio, images in NeuralChroma and simple SVGs in NeuralVektor. Review the first compatible file before adding it to a project.
- Check Activity if a provider cannot deliver a usable file. A provider may charge for a generation even when the reply is lost. Check its history before retrying.
- Complex inputs, uploads, unsupported formats and jobs requiring a later lookup may remain browse only. Tests use local providers and cannot guarantee third-party availability.

## Suite 0.2.4 · Hub connections on Mac, Windows and Linux

Neural Hub 0.2.0 build 18 for Apple silicon Mac and build 2 for Windows x64 and Linux x86-64. The four editor versions are unchanged.

- Connect to Dreamina in **Connections**, or paste a compatible HTTPS MCP URL and review where browser sign-in will take you.
- Leave **Remember this account** on to reconnect when Hub opens online. Hub can renew access when a provider supplies a refresh token. Turn it off for a single session.
- Disconnect removes the saved sign-in on this computer. Local programs and loopback servers still need your approval. Browsing tools does not add new editor actions.

## Suite 0.2.3 · Apple silicon Mac

- Choose **All users** to install in Applications, or **Only me** to install in your home folder. Settings, models and provider connections stay private to each account.
- Move an existing installation with the complete Mac kit. Setup checks each editor before switching and keeps a backup of the previous personal apps.
- Fixed a Finder launch problem where macOS could open a signed app from a temporary location and Hub would reject its registration. Setup checks each app with Gatekeeper before publishing it.
- Setup asks the background service to exit when idle. It waits for an older service automatically and protects apps running in another Mac login.
- Hub 0.2.0 build 17 and all four Mac editors use the updated registration checks. The Windows and Linux downloads remain on suite 0.2.2.

## Suite 0.2.2 · Windows x64 and Linux x86-64

The [complete kits](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/desktop-v0.2.2) bring Neural Hub 0.2.0 build 1 to Windows and Ubuntu 24.04. Each kit includes OVP Studio 0.10.0, NeuralChroma 1.8.0, NeuralVektor 1.2.0 and Audacity Studio 0.6.0. Extract everything and open **Installer → Install Neural Hub**.

- Launch registered editors from **Apps**. Hub verifies packages at installation and checks the identity of connecting editors.
- Manage provider connections and review MCP tools, sign-in methods and editor permissions. Available operations vary by editor. Quitting Hub ends provider sessions.
- Set up the optional local help model separately. Read the included Hub guide or browse the online manuals without downloading the model.
- Look for update reminders at launch and about every six hours. **Check for Updates** compares compatible signed builds. You control when to install.
- Existing standalone editor downloads remain available. They use their own connections and updater channels.

See [installation and system requirements](docs/Desktop%20installation.md), [the exact source revisions](scripts/desktop-sources.json) and the notices inside each kit.

## Suite 0.2.2 · Neural Hub 0.2.0 build 16 for Mac

Update Hub to get the new browser sign-in and update reminders. The four editors are unchanged from Suite 0.2.1. The complete kit and individual installers include the updated Hub. The offline manuals now point to this release’s downloads.

### Connecting to providers

- Scenario accepts a matching API key and secret in two masked fields. Browser sign-in remains the default. Higgsfield uses its MCP sign-in and no longer offers developer API keys.
- Reconnect or review a local server again in the same entry. A failed or cancelled attempt keeps the last verified tool list.
- Hub handles malformed sign-in replies, rejects expired grants, and distinguishes a permissions problem from a missing login.

### Update reminders

- On Mac, Hub checks for new builds of itself and installed editors at launch and every six hours. A banner takes you to Apps. Choose **Remind Me Tomorrow** for the builds you’ve seen or turn automatic checks off in Settings.
- Offline Mode keeps the check in your selected installer folder. When online, Hub also checks the signed release list. You still approve each download and installation.

### Browser sign-in

- Browser sign-in uses Hub’s public client information or automatic registration. The developer form opens only if you choose to supply your own client ID.
- Hub recognizes Scenario’s and Magnific’s identity defaults. Suno uses its API permission to list tools and can include visuals. Hub discards refresh tokens and rejects unrelated grants. A permissions mismatch and a provider refusing access now have distinct messages.
- Hub preserves the service’s exact resource address during sign-in. Black Forest Labs uses the current FLUX endpoint and no longer offers the retired API-key address.

Provider sessions end when you quit Hub or the provider expires access. You can reopen an editor while Hub stays running. Connecting to a provider retrieves its tool list. Editor actions still depend on each editor’s integration.

## Suite 0.2.1 · Mac help update

Ask in NeuralVektor, NeuralChroma and Audacity Studio can look up answers in the installed manuals. Neural Hub and OVP Studio stayed at the builds in 0.2.0.

## 0.2.0 · Neural Creative Suite

### Shared help

- Ask in all four editors searches the installed lessons, explains prerequisites and can point to the next control. Help works offline and leaves the edit to you.
- **Neural Hub → Local AI** manages a single optional Liquid AI LFM3-1.7B installation. Review the model terms before download or import from OVP Studio, then enable reading highlights separately per editor. The installers include the local helper and notices. Model weights stay out of the kit.

### Installation, connections and manuals

The four Mac editors now share the same **Manage Hub Connections…** command in the application menu. Choose **Help → Neural Hub Help** for the offline guide. Hub 0.2.0 works with NeuralChroma 1.8.0, NeuralVektor 1.2.0, Audacity Studio 4.2.0 and OVP Studio 0.10.0.

- **Apps** in the Mac sidebar lets you install, open and update editors. Download editors directly in Hub or select a local kit. Setup remembers the folder you used. **Check for Updates** checks that folder and, with networking enabled, the suite website. You decide which updates to install.
- Installer confirmations wait for other dialogs and stay available when you switch pages. If a newer kit adds a model helper, update Hub first and then return to Apps. Previously installed editors keep their registrations.
- The five manuals share OVP Studio’s reading layout and search. The complete Mac kit includes one offline copy in Hub. The new NeuralChroma icon uses the aperture on its own.
- An editor installer includes the SwiftUI Hub. If it is missing, setup installs both together or cancels both. A compatible existing copy can be reused. Later editor installations preserve previous registrations.
- Setup checks signatures, package contents and available versions, coordinates with other installers and recovers interrupted replacements. A running broker accepts additional editor registrations.
- Mac setup checks the bundled helpers and libraries when calculating the minimum macOS version. The audio and video packages include compatible Qt and FFmpeg dependencies.
- The [credits](https://themarco.github.io/NeuralCreativeSuite/credits.html) include contributors, translators, AI model authors and library projects. Search for a name or filter by app.
- **Connections** offers 14 providers and custom MCP servers. Select an editor to see which actions are available. Start in that editor to review the result in the right document.
- [Mac installation](docs/Installing%20on%20Mac.md) and [first project](docs/Using%20Neural%20Hub.md) cover setup, the offline tools and handoff into OVP.

### Availability and limitations

The [Mac release](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/v0.2.0) includes the signed, notarized Hub and four editor installers for Apple silicon, a complete kit and SHA-256 checksums. Windows and Linux editions continue to use their existing downloads. Credentials are kept for the active Hub session. Existing accounts and paid workflows stay in the editors. See the [engineering notes](docs/HANDOFF.md) for tested capabilities and remaining work.

## 0.1.0 · First integration

Introduced the local broker, shared SDK, provider directory, SwiftUI manager, editable vector and color results, audio reference tones and reviewed media delivery to OVP Studio.
