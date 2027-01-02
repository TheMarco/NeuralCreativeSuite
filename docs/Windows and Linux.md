# Neural Hub on Windows and Linux

Neural Hub keeps your suite apps, local AI and service connections in one place. It runs under your user account. Save your work and close older copies of Hub and the editors before setup.

## Install the suite

Choose a kit for your computer. The Windows build requires x64 Windows, Microsoft Edge WebView2 and the Microsoft Visual C++ v14 x64 Redistributable. On x64 Linux use a desktop session with WebKitGTK 4.1. The Linux build targets Ubuntu 24.04. Editors also use native libraries described with their downloads.

1. Download from the [Neural Creative Suite releases](https://github.com/TheMarco/NeuralCreativeSuite/releases). Compare the archive with the published SHA-256 checksum. Extract the whole archive to a local folder.
2. Run **Install Neural Hub** as your own user. Keep the **Packages** directory next to it. On Linux use an archive tool that preserves executable permissions.
3. Check the list of included applications, then choose **Install**. Setup verifies the signed package records and contents. If the files fail verification, get a fresh copy from the release page.
4. Choose **Open Neural Hub**. Later, look for **Neural Hub** in your applications menu. In **Apps**, open an installed editor. Independent editor downloads and test builds do not enroll in this installation. Opening a project does not copy it into Hub.

## Connect a provider

In **Connections**, choose **Go online** if prompted. Select **Add MCP server**, pick a service, and start browser sign-in. Review the permissions on the service’s site. Leave the developer client option off unless you manage your own registration.

- For **Scenario**, use browser sign-in or enter a matching API key and secret in the two separate fields.
- For **Higgsfield**, use your account or its MCP token. For **Replicate**, the service may request a token on its own page.
- To use a **Custom URL**, enter a trusted HTTPS MCP endpoint. For a server on your own computer, use its loopback address without credentials.
- To use a **Local program**, choose a trusted standalone executable and enter one argument per line. Leave passwords and keys out of the arguments. Check the file location and fingerprint before authorizing it. It runs with your user permissions and can access files and the network.

Choose **Review** to see a server’s tools. This check sends no project and runs no generation. An editor can offer only the operations it supports. Its own provider sign-in may still be required. Choose which editors can request operations, review each result and apply it in the editor.

**Suite 0.2.5 includes Hub 0.2.0 build 3.** Choose Dreamina or paste a remote MCP endpoint in **Custom URL**. Check the sign-in service, browser destination, server receiving the token and permissions before choosing **Trust and continue**. Leave **Remember this account** on to reconnect online after restart. Hub protects saved sign-ins with Windows Credential Manager or the Linux Secret Service. If the system store is unavailable, Hub keeps the new connection for this session only. Disconnect removes the saved sign-in locally. Local servers require approval each time.

Closing an editor leaves Hub connections in place. In kits without the Remember option, quitting Hub clears them. When access expires, choose **Review → Reconnect**. If a check fails temporarily, use **Check Again**. Disconnect an account to end its session. **Settings → Work offline** pauses network checks.

## Create with a connected provider

Open **Create in Neural Hub…** in a suite editor. Choose a compatible tool and account. Review the values and click **Run once**. OVP Studio can receive MP4 video, images and audio. Audacity Studio receives audio, NeuralChroma receives images and NeuralVektor receives simple SVGs. Review the result in the editor before importing it.

A server can list tools that need uploads, a separate job lookup or unsupported file formats. These may only be available to browse. If a call loses its reply, check the provider’s history before spending credits again.

## Help and local AI

The optional model is a separate download of about 1.1 GB. Open **Local AI** in Hub to review the terms and storage requirement. To let the model highlight relevant passages in a supported editor, enable local help for that editor. You can read the [suite manuals](https://themarco.github.io/NeuralCreativeSuite/#guides) without installing the model. The Mac sections describe a different interface.

## Updates and recovery

Use **Apps → Check for Updates**. Hub checks for compatible signed versions at startup and about every six hours. Offline checks use the original installer folder. In online mode Hub also requests the same small public release list for everyone. The comparison happens locally. **Remind Me Tomorrow** hides the reminder for that build for a day. Turn automatic checks off in **Settings** if you prefer.

A check does not install anything. To update, close the editors and Hub, then run setup from the newer extracted kit. For a missing file, run the same verified installer again. Keep your projects and backups separate from the application files.

The stable Hub profile is under `%LOCALAPPDATA%\NeuralHub` on Windows or `$XDG_DATA_HOME/NeuralHub` on Linux (normally `~/.local/share/NeuralHub`). Test builds use separate profiles. Do not copy registrations between them.
