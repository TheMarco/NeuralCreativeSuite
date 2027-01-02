# Testing Neural Hub on Windows and Linux

For the public kit, follow [Install the suite](Desktop%20installation.md).

This is a test build for one user account. It keeps its Hub settings, connections, model and credentials in a separate test profile. It does not upgrade your public copy of Neural Hub. The editors still use their normal preferences, so use a test project for the walkthrough.

## Install and open

1. Extract the whole installer directory to your computer. Keep **Packages** next to **Install Neural Hub**. On Linux you need WebKitGTK 4.1 and a desktop session. On Windows you need WebView2.
2. Run **Install Neural Hub** as your own user. On Linux the file must be executable. Check the package list and select **Install**. No administrator access is required.
3. Select **Open Neural Hub** or open **Neural Hub (Test)** from your applications menu. In **Apps**, open a suite editor. Each editor must come from the matching test build.
4. To add an editor, run the installer with its additional signed package. Quit the editors and Hub before replacing an existing build. The installer checks each file before activating the new set. Older files stay on disk.

Hub starts offline. In **Connections**, choose which editors may request an operation. Use **Discover** to try a local palette. If an editor asks for an asset, check its name, review the result and send it back to that editor. The editor controls what lands in the document.

**Local AI** is optional. Read the terms and download size first. You can read the manuals offline without a model. After installing it, enable local help in each editor where you want a relevant passage highlighted. No model weights are part of the kit.

## Check for updates

Open **Apps → Check for Updates** at any time. When Hub starts and about every six hours while it’s open, it checks your original installer folder for compatible signed builds. Keep the extracted kit on a local disk. In online mode Hub also asks the suite website for a small list of releases. The same public list is requested for everyone. Hub compares the versions on this computer.

Choose **Review Updates** to see what changed or **Remind Me Tomorrow** to hide the reminder for 24 hours. A newer build can alert you sooner. You can turn automatic checks off in **Settings**. Hub never downloads or installs an update during a check. For a local update, quit Hub and the editors and run **Install Neural Hub** from the updated kit.

Test kits have their own signing keys and ignore public builds signed with the release key. To try the reminder, use a newer package from the same kit builder and signing key.

## Connect a service or your own MCP server

1. Open **Connections → Add MCP server**. Choose **Go online** when you’re ready. This setting applies to the test profile, including checks on this computer. Pick a provider or choose **Custom URL** or **Local program**.
2. For a URL, use the MCP endpoint supplied by the service. Public servers require HTTPS. Use **MCP token** only with a trusted public server. Local servers use a loopback address with no credentials. For a named provider, choose a supported sign-in method. Browser sign-in opens your normal browser.
   For Scenario, choose **Sign in with browser** or **Key and secret**. Paste the key and secret from the same team into separate fields. For Higgsfield use your account sign-in. Replicate may ask for your API token on its own page.
3. For a local program, paste the full path or drag a standalone executable into the window. Enter simple arguments one per line. Leave out passwords and keys. Click **Inspect program**, check the path, arguments and file fingerprint, then confirm only if you trust the program. Hub launches a temporary copy with your user permissions. It can access files and the network. Scripts, package managers, network drives on Windows and programs that need neighbouring files are unsuitable.
4. **Review** shows the tools the server reported. Discovery does not run tools or send a project. The editor access list controls compatible actions separately. A custom tool does not automatically become an editor command. If an editor supports connecting directly to a service, it may require its own sign-in.
5. For builds with **Remember this account**, verify the custom URL approval page, then close and reopen Hub. Check that saved accounts reconnect online, session-only accounts disappear and offline mode makes no requests. Verify expiry with and without renewal. Disconnect one saved account, restart and check that the others remain. If access expires, choose **Review → Reconnect**. The new tool list replaces the selected entry after a successful check. **Review again** asks you to approve a local server each time. Closing the Hub process clears session-only credentials. **Settings → Work offline** pauses server checks.

## Maintainers

Use Python 3.11+, the pinned Rust toolchain, OpenSSL 3, CMake and Ninja. On Windows use the x64 Visual Studio development environment. On Linux install the Tauri development packages in the desktop workflow. Run these commands in a fresh, private build directory outside the repository.

```sh
python scripts/desktop_kit.py build ../desktop-test
python scripts/desktop_kit.py check ../desktop-test
python scripts/desktop_kit.py locate ../desktop-test
```

For a later revision of the same version, use the same private build directory and key and increment `--build-number` on `build` or `add`. The default is 1. The generated `desktop-updates.json` is a test fixture. Never publish it. The check command tests both the signed local packages and the signed release list with a temporary build increase, then restores the package.

The first command builds the manager, broker, help runtime and native SDK. The check command runs the per-user setup on this machine. For editor testing, set `NEURAL_HUB_SDK` to the absolute path of `../desktop-test/SDK` when compiling the editor. Match the compiler and target in `SDK/rustc.txt`. OVP on Windows builds a matching GNU SDK in UCRT64. Stage the editor’s complete runnable directory, including native dependencies and license notices. Keep the executable at the package root on Windows. Linux also accepts the contents of the app’s `usr/` directory, with the executable in `bin/` and its private resources in `lib/<product name>/`. Include just one copy of the executable. Before running the installer, add the directory to the kit with its actual version.

```sh
python scripts/desktop_kit.py add ../desktop-test --editor ovp --version 0.10.0 --payload ../ovp-payload
```

The editor test branches pin the Hub revision in their workflows. Each runner builds the native desktop UI and executable, runs the test installer, then calls `--check-neural-hub` from the installed executable and an identical copy outside the installation. Only the enrolled copy should succeed. The check reads help availability without downloading the model. NeuralVektor also starts its installed Node engine and creates a blank document to check the resource paths. Check each editor’s native engines and notices separately before distributing any complete kit.

Only copy the **Installer** directory to another test machine of the same OS and architecture. Never include `desktop.pem`, the build directory, your Hub data or model weights. The kit uses its own ephemeral test key. Its signature checks bind package identity, version, target architecture, OS, test channel and file digests. This does not sign or notarize a public installer. No release or website deployment runs in the desktop test workflow.

Hub data lives under `%LOCALAPPDATA%\NeuralHub-testing-<id>` or `$XDG_DATA_HOME/NeuralHub-testing-<id>` (normally `~/.local/share/NeuralHub-testing-<id>`). Each test key has its own ID, so an unrelated kit starts with a fresh profile. To test an update, move the old Installer directory aside and build again in the same private directory with the same key. Before removing a test profile, disconnect services and remove optional models in Hub. Exit Hub and all test editors. Only remove the test directory and its **Neural Hub (Test)** shortcut. Keep any data you still need.
