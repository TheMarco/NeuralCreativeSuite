# Neural Hub for Mac

Mac suite 0.2.6 includes Neural Hub 0.2.0 build 20 and NeuralChroma Mac 1.8.0 build 1.8.4. Save your work and quit Hub and the editors with **⌘Q**. Quitting Hub ends sessions you chose not to remember. Setup asks an idle service to close automatically. Before build 17, allow five idle minutes for the service to close.

**All users** installs in **Applications → Neural Creative Suite**. **Only me** installs in **Home → Applications → Neural Creative Suite**. Each Mac account has its own settings and provider connections. To move a personal installation, open **Install Neural Hub** in the complete kit and choose **All users → Move and Update**. Keep the installers together. Setup backs up your original apps and keeps your settings and projects in place.

## Manage your apps

Open the ZIP and run **Install Neural Hub**. Choose **Show in Finder** to locate the installed apps or **Open Neural Hub** to get started. In **Apps**, select **Install** beside an editor. Hub starts offline. Turn off Offline Mode when prompted to download the editor, or choose the complete kit’s **Installers** folder to stay offline. Review the package and confirm. The button changes to **Open** when the editor is ready. Each editor installer includes Hub.

Starting with Mac build 13, Hub checks for newer builds of itself and your installed editors at launch and every six hours while open. Offline Mode keeps the check local. Going online also checks the suite website. Choose **Review Update** to open **Apps**, or **Remind Me Tomorrow** to hide the banner for those builds. A newer build can still appear. Turn off **Settings → Automatically check for updates** to check manually instead. A check never downloads an installer, quits an app or sends your project.

**Check for Updates** looks in the selected installers folder and, when network access is enabled, on the suite website. Use **Change Folder…** to switch to a newer kit. If you see **Update Hub first…**, finish that step and reopen **Apps**. Save your work and quit the editor before updating it. The Mac kit’s **Read Me** covers system requirements and recovery.

## Connect an agent to NeuralChroma Mac

Update Neural Hub to build 20 and NeuralChroma Mac to 1.8.0 build 1.8.4. Open an image and choose **Agent → Connect Agent…** in NeuralChroma. Copy the setup for your client, restart the client and click **Start Local MCP Server**. Ask “What layers are in this image?” Choose **View Only**, **Allow Editing** or **Deny** above the canvas. A client can send previews and layer names to its AI service. Only approve requests you started.

Use **Stop Server** to end access. Switching or closing the tab stops sharing. An edit already in progress can finish. Use **⌘Z** to undo and save when ready. The local server uses stdio. For external generation services, use **Manage Hub Connections…**. [Full setup instructions](https://themarco.github.io/NeuralCreativeSuite/guides/image/manual/#reference-mac-start-the-local-mcp-server)

## Open Hub from any editor

On Mac, click the editor’s name next to the Apple logo and choose **Manage Hub Connections…**. This works before opening a project. All four apps open the same provider list.

## Find the right step with local AI

Start in the editor’s **Ask** window. Type what you see, such as “The picture looks too green.” The editor searches its own manual, shows the instructions and can point you to a control. You can do all of this offline without installing anything.

Choose **Show me** to follow the steps in the editor. **Why?** explains what a control does. **Stuck?** gives you something to check, such as whether you selected an audio clip or the whole track. To ask “Where is that?” or “That didn’t work” about the current step, choose **Ask about this**.

**Optional highlighting.** LiquidAI LFM3-1.7B reads your question and a few relevant manual passages locally. It picks a passage to emphasize. It can pick the wrong one, so the full instructions stay available. Help doesn’t edit your work. Keep personal information out of the question.

1. Open **Neural Hub → Local AI**. Allow 1.1 GB on disk. If you already downloaded the model in OVP Studio, choose **Review & copy from Studio…**. This works offline. It leaves the old copy untouched and needs space for the additional file.
2. For a fresh download, open **Settings** and turn off **Offline Mode**. Return to **Local AI** and choose **Review & download…**. The model comes from Liquid AI on Hugging Face. Review the separate model license, check your eligibility and confirm the installation. You can turn Offline Mode back on when it’s finished.
3. Open help in each editor where you want highlighting and choose **Use local AI**. Only those editors send questions to Hub on your computer. Each request may take a few seconds and consume memory and battery. You can keep working with the manual while it runs.
4. To switch off one editor, choose **Turn off** next to it in **Local AI**. To free space, choose **Remove model…**, check the affected editors and confirm. This leaves manuals, media, projects and any earlier Studio copy alone.

If the model is unavailable, keep using the manual. For a missing helper, reinstall the matching Neural Hub app. For interrupted setup, remove the incomplete copy and try again.

## Connect a provider

1. Open **Neural Hub** and click **Connections** in the sidebar. Search by name or scroll through the provider list. Click **Connect…** on the one you want.
2. If Hub is offline, click **Enable Network**. This changes Hub’s own network setting. You still decide when to connect.
3. Choose the sign-in method shown. Use the browser for an account or enter a key in the masked field. For Google Design, just click **Connect**. Hugging Face also offers a public connection.
4. **Connected** means the server returned a tool list. Open **Manage** to inspect the list, check it again or disconnect. A provider may offer more tools than an editor can use.

Use **Browser sign-in** first. If you manage Scenario API credentials, Mac build 15 adds **Key and secret**. Copy the two values from the same team into separate masked fields. Leave encoding to Hub. For Higgsfield, use browser sign-in. If Replicate asks for an API token, enter it on Replicate’s own page.

**Dreamina and custom browser sign-in.** Choose **Dreamina → Connect… → Sign In with Browser**. The server is `https://www.dreamina.com/mcp` and Dreamina signs you in at `dreamina.capcut.com`. For an unlisted service, choose **Add MCP Server → Custom URL**, paste the full HTTPS MCP address and choose **Browser sign-in**. Check the server that will receive the access token, the sign-in service, the page that will open and the permissions. Choose **Trust & Continue** only if you recognize them. For servers without compatible browser sign-in, use the method your provider documents.

**Do I have to reconnect every time?** Leave **Remember this account** on to save a remote sign-in on this Mac. Keychain protects the key that encrypts your sign-in. Hub checks the tool list when you reopen Hub online. If the provider allows renewal, Hub can refresh access without opening a browser. Choose **Manage → Disconnect** to remove the saved sign-in. Disable Remember for a single session. If Keychain is locked, unlock it and reopen Hub. Only remove unreadable sign-ins if you’re ready to sign in again.

Mac build 17 and earlier need a fresh sign-in after you quit Hub. You can close and reopen any editor while Hub stays open. If access expires during a session, open **Manage → Reconnect…** in Mac build 15 or later. The last verified list stays in place until the new one arrives. **Add Account…** creates a separate entry. For local servers, choose **Review Again…** to give fresh approval.

For your own server use **Add MCP Server** (⌘N). Choose **Custom URL** for a remote HTTPS endpoint or an approved local address. Choose **Local program** for a standalone MCP executable. Review the resolved path, arguments and SHA-256 fingerprint. A program runs with your Mac user permissions. Use only software you trust. The Local ComfyUI preset needs a running MCP bridge.

Never paste a key into a URL, a program argument, a chat or a connection name. For regular sign-in, leave **Use my own registered client ID** off. Choose **Sign In with Browser**, approve the requested access on the service’s own page and return to Hub. If you opened the developer form by mistake, choose **Cancel** and start browser sign-in again. A client ID identifies an app. Never paste a password, API key or token there. Disconnecting clears access in Hub. Manage the provider’s own authorizations on its website.

## Run a connected tool

Update Hub and your installed suite editors together. Older editors may offer fewer formats or reject a result.

1. In **Connections**, open **Manage** next to your account. The tool count includes everything the server lists. **Browse only** means Hub has no compatible editor action for that tool.
2. Select the editor in Hub’s sidebar. Check access for the type of file you want. Open the destination project in your editor and choose **Create in Neural Hub…**.
3. Expand the tool under the account you want. If two services do the same job, you choose which one gets the request. Fill in the fields and review the tool, account and values. Choose **Cancel** to go back or **Run once** to approve this request. Connecting, remembering a sign-in or enabling editor access never grants standing permission to run a generator.
4. Check **Activity** and return to your editor to review the first compatible result. A provider may charge you even if its reply never arrives or the file cannot be imported. If the outcome is unknown, check your provider’s history before trying again. Hub won’t retry the generation or switch accounts for you.

OVP Studio accepts MP4 video, images and audio. Audacity Studio receives audio, NeuralChroma receives images and NeuralVektor receives simple SVG artwork. Hub can convert JPEG, WebP and PNG images to PNG and supported MP3 and WAV audio to WAV. A provider that offers several file types can appear in several editors.

Hub looks for tools with simple fields such as text, numbers, switches and menus. It can read a supported file in the response or fetch it from a public HTTPS link. Hub sends the inputs you review and leaves project files in the editor. Only approve local programs you trust with your user permissions. Tools that require file uploads, complex fields or polling a job number may need the provider’s own interface. If Hub inferred the format from a name, check the provider’s description before approving.

## Use an editor

Start with **Create in Neural Hub…** in the editor to put something into a project. Hub shows only compatible choices. Choose **Run once** for a connected tool or **Create for Review** for a built-in tool, then return to the editor to review and apply the result. Select an editor on the left in Hub to see its instructions and permissions.

| Editor | Where to start | Available through Hub |
|---|---|---|
| NeuralChroma Mac | In the color dock below the swatches | Provider images, foreground palettes and a solid-color PNG |
| NeuralVektor | AI & MCP → External MCP | Simple SVG artwork, editable Lucide SVGs and color palettes |
| Audacity Studio | AI & MCP → AI & MCP Studio (Audio Generation) | Provider audio or a reference tone for a new track |
| OVP Studio | File → Create in Neural Hub… | MP4 video, audio and images |

Google Design can supply Material colors to Chroma and Vektor. Hub asks before sending a color or search, unless that editor has remembered permission. To stop sharing, turn off access on the editor page. Existing projects keep their imported assets.

**Discover** groups services by creative task. Expand **Preview tools in Hub** within a task to try a tool without editing a document. Names of fonts and symbols are search results. Hub does not install them.

If a tool is browse only, use the provider’s own workflow. Adding a provider in Hub does not change an editor’s existing login. Mac Voices stays in Audacity Studio.

## Send an approved result to OVP Studio

1. Create an audio tone from Audacity Studio or a color card from Chroma. Review it there.
2. Open **Activity** in Hub (⌘3) and click **Send to OVP Studio**. This sends the original generated file.
3. In OVP Studio choose **File → Import from Neural Hub…** within ten minutes. Review the target project and cut. The approved file goes into the media library.

## Troubleshooting

For **Magnific** and **Suno**, use Mac build 14 or later. Leave the advanced client ID option off. Magnific may include email, profile and offline access. Suno requires API access to list tools and may include visuals. Review the permissions in your browser. Listing tools won’t generate media or spend credits.

If Hub cannot reach a provider, check **Settings → Offline Mode** and the exact MCP address. If a server rejects a credential, use the account for that server. Click **?** for help. If two editors are waiting, choose the intended one under **Waiting for you**.

Rerun an editor’s installer to repair a missing Hub. If setup finds an unrecognized copy, move that copy to a backup folder before trying again. Keep project backups when switching versions.
