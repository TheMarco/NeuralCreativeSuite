# Neural Hub for Mac

## Manage your apps

In the Mac kit, open **Install Neural Hub**, then select **Open Neural Hub**. In **Apps**, use **Install** beside any of the four editors. Review the package and confirm. The button changes to **Open** when the editor is ready. Each editor also has its own installer that includes Hub.

**Check for Updates** looks in the selected installers folder and, when network access is enabled, on the suite website. Use **Change Folder…** to switch to a newer kit. If you see **Update Hub first…**, finish that step and reopen **Apps**. Save your work and quit the editor before updating it. The Mac kit’s **Read Me** covers system requirements and recovery.

## Open Hub from any editor

On Mac, click the editor’s name next to the Apple logo and choose **Manage Hub Connections…**. This works before opening a project. All four apps open the same provider list.

## Connect a provider

1. Open **Neural Hub** and click **Connections** in the sidebar. Search by provider name or scroll through the 14 providers. Click **Connect…** on the one you want.
2. If Hub is offline, click **Enable Network**. This changes Hub’s own network setting. You still decide when to connect.
3. Choose the sign-in method shown. Use the browser for an account or enter a key in the masked field. For Google Design, just click **Connect**. Hugging Face also offers a public connection.
4. **Connected** means the server returned a tool list. Open **Manage** to inspect the list, check it again or disconnect. A provider may offer more tools than an editor can use.

For your own server use **Add MCP Server** (⌘N). Choose **Custom URL** for a remote HTTPS endpoint or an approved local address. Choose **Local program** for a standalone MCP executable. Review the resolved path, arguments and SHA-256 fingerprint. A program runs with your Mac user permissions. Use only software you trust. The Local ComfyUI preset needs a running MCP bridge.

This development build keeps provider sign-ins only while Hub is open. Never paste a key into a URL, a program argument, a chat or a connection name. If a provider requires its own OAuth client registration, Hub shows the callback and asks for a public client ID. If you do not have one, choose another available sign-in method. Disconnecting clears access in Hub. Manage the provider’s own authorizations on its website.

## Use an editor

Start with **Create in Neural Hub…** in the editor to put something into a project. Hub shows only compatible choices. Click **Create for Review**, then return to the editor to review and apply the result. Select an editor on the left in Hub to see its instructions and permissions.

| Editor | Where to start | Available through Hub |
|---|---|---|
| NeuralChroma Mac | In the color dock below the swatches | Foreground palettes and a solid-color PNG |
| NeuralVektor | AI & MCP → External MCP | Editable Lucide SVGs and color palettes |
| Audacity Studio | AI & MCP → AI & MCP Studio (Audio Generation) | A reference tone for a new track |
| OVP Studio | File → Create in Neural Hub… | Audio and image intake |

Google Design can supply Material colors to Chroma and Vektor. Hub asks before sending a color or search, unless that editor has remembered permission. To stop sharing, turn off access on the editor page. Existing projects keep their imported assets.

**Discover** groups services by creative task. Expand **Preview tools in Hub** within a task to try a tool without editing a document. Names of fonts and symbols are search results. Hub does not install them.

The other providers currently support connecting and inspecting their tools in Hub. Use the editors’ existing provider workflows for paid or uploading actions. Adding a provider in Hub does not change an editor’s existing login. Mac Voices stays in Audacity Studio.

## Send an approved result to OVP Studio

1. Create an audio tone from Audacity Studio or a color card from Chroma. Review it there.
2. Open **Activity** in Hub (⌘3) and click **Send to OVP Studio**. This sends the original generated file.
3. In OVP Studio choose **File → Import from Neural Hub…** within ten minutes. Review the target project and cut. The approved file goes into the media library.

## Troubleshooting

If Hub cannot reach a provider, check **Settings → Offline Mode** and the exact MCP address. If a server rejects a credential, use the account for that server. Click **?** for help. If two editors are waiting, choose the intended one under **Waiting for you**.

Rerun the editor’s installer to repair a missing Hub. The separate raw development kit includes **Register.command** for registering that kit as a whole. Keep the original editor installations and project backups when switching versions.
