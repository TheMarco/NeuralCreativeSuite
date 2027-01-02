# Install Neural Creative Suite on Windows or Linux

[Get Suite 0.2.5 and checksums](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/desktop-v0.2.5) · [Hub guide](https://themarco.github.io/NeuralCreativeSuite/guides/hub/#windows-linux) · [Mac instructions](https://github.com/TheMarco/NeuralCreativeSuite/blob/v0.2.5/docs/Installing%20on%20Mac.md)

The complete kit installs **Neural Hub 0.2.0 build 3**, **OVP Studio 0.10.0**, **NeuralChroma 1.8.0**, **NeuralVektor 1.2.0** and **Audacity Studio 0.6.0** for your user account. Get this kit if you want the editors to connect to Hub. Standalone downloads have their own update and connection settings.

Save your work and quit Hub and the editors. Extract the whole kit to a local folder and leave **Packages** beside **Install Neural Hub**. Keep your projects outside that folder. You can keep an existing standalone editor. Use **Apps** in Hub to open the suite copy.

## Create with a connected provider

Open **Create in Neural Hub…** in a suite editor. Choose a compatible tool and account. Review the values and click **Run once**. OVP Studio can receive MP4 video, images and audio. Audacity Studio receives audio, NeuralChroma receives images and NeuralVektor receives simple SVGs. Review the result in the editor before importing it.

A server can list tools that need uploads, a separate job lookup or unsupported file formats. These may only be available to browse. If a call loses its reply, check the provider’s history before spending credits again.

## Windows x64

1. Install [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) and the [Visual C++ v14 x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe) if needed.
2. Download the Windows ZIP and **SHA256SUMS** from the release page. In PowerShell, open the download folder and run the command below. Compare the hash with the Windows entry. If they differ, stop and download again.
3. Choose **Extract All**. Open the **Installer** folder and run **Install Neural Hub.exe** as your regular account. The installer verifies the suite package signatures. The Windows executable has no Authenticode publisher signature, so Windows may identify the publisher as unknown.

```powershell
Get-FileHash -Algorithm SHA256 .\Neural-Creative-Suite-0.2.5-Windows-x64.zip
```

## Ubuntu 24.04 x86-64

Use a desktop session. These instructions target Ubuntu 24.04. Package names may differ on other distributions. Install the runtime dependencies with your package manager. Only this step needs administrator privileges.

```sh
sudo apt update
sudo apt install bubblewrap curl ffmpeg gstreamer1.0-plugins-good gstreamer1.0-pulseaudio \
  libappstream5 libasound2t64 libayatana-appindicator3-1 libdouble-conversion3 libgl1 \
  libglibmm-2.68-1t64 libgsl27 libgtk-3-0t64 libjack-jackd2-0 libopencolorio2.1t64 \
  libpoppler-glib8t64 libpulse0 librsvg2-2 libsndfile1 libvulkan1 libwebkit2gtk-4.1-0 libxdo3 \
  libxkbcommon-x11-0 mesa-vulkan-drivers python3 xdg-utils
```

Download the Linux archive and **SHA256SUMS** into the same folder. Open a terminal in that folder. Continue only if the Linux archive shows **OK**.

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

Extract into an empty folder and start the installer as your own user.

```sh
mkdir -p Neural-Suite-0.2.5
tar -xzf Neural-Creative-Suite-0.2.5-Linux-x64.tar.gz -C Neural-Suite-0.2.5
cd Neural-Suite-0.2.5/Installer
./"Install Neural Hub"
```

## First launch

1. Check the five app names and select **Install**. If verification fails, download a fresh copy of the kit. Never mix packages from different downloads.
2. Choose **Open Neural Hub**. Later you can find **Neural Hub** in the Windows Start menu or your Linux applications menu.
3. Open **Apps** and launch an editor. You can create or open a project without signing into an AI service.
4. To connect a service, open **Connections → Add MCP server**. Allow online access if prompted. Check the permissions, sign in with the provider, then review the available tools. The operations you can use depend on the editor. Sign-ins without **Remember this account** end when you quit Hub.
5. **Local AI** offers an optional help model. The helper needs a CPU with SSE4.2, AVX, AVX2, FMA and F16C. Read the terms before downloading about 1.1 GB. You can use the [suite manuals](https://themarco.github.io/NeuralCreativeSuite/#guides) without it. The Mac chapters show a different interface.

## Updates and repair

**Apps → Check for Updates** looks for matching signed packages. Automatic checks run at startup and about every six hours. Online mode also checks a small public release list. Offline mode uses the original extracted installer folder. Save and quit before running a newer kit. Hub asks before installing anything. Run the same verified kit again to repair missing files.

Hub keeps the installed packages and profile under `%LOCALAPPDATA%\NeuralHub` on Windows and `$XDG_DATA_HOME/NeuralHub` on Linux, usually `~/.local/share/NeuralHub`. Test kits use separate profiles. Moving an executable out of its installation breaks its connection to Hub. If an editor cannot connect, reopen it from **Apps**.

The installer includes **Using Neural Hub.md**, **Sources.md**, source records and notices. [Report a problem](https://github.com/TheMarco/NeuralCreativeSuite/issues) with your OS, app versions, exact error and the step that failed. Remove personal information, account details and credentials.
