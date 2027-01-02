# Install on this Mac

[Download Neural Hub](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.6/Install-Neural-Hub-0.2.0-macOS-arm64.zip) · [Complete offline kit](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.6/Neural-Creative-Suite-0.2.6-macOS-arm64.zip) · [Release notes and SHA-256 checksums](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/v0.2.6)

Public installers from Neural Creative Suite are signed with Developer ID and notarized by Apple. Keep project backups when switching versions. A kit you compile yourself uses separate development signatures and a separate Hub profile.

These builds require a Mac with Apple silicon. Check the macOS version in **Apple menu → About This Mac**.

| App | Version | Minimum macOS |
| --- | --- | --- |
| Neural Hub | 0.2.0 build 20 | 14 |
| Audacity Studio | 4.2.0 | 14 |
| NeuralChroma Mac | 1.8.0 build 1.8.4 | 15 |
| NeuralVektor | 1.2.0 | 27 |
| OVP Studio | 0.10.0 | 27 |

## Choose where to install

- **All users** puts the apps in **Finder → Applications → Neural Creative Suite**. This is the default for new installations when your account can write to Applications. Use the Mac account that installed the suite to manage its updates. Other users can run the apps with their own settings, provider sessions and local models.
- **Only me** puts the apps in **Finder → Go → Home → Applications → Neural Creative Suite**. Choose this if you lack permission to install for everyone or prefer a personal copy. Existing personal installations stay selected until you choose to move them.

## Move an existing installation

1. Save your projects and quit the editors and Hub with **⌘Q**. Ask anyone else using these apps on this Mac to quit them. Sign-ins without **Remember this account** end when you quit Hub.
2. Download the **complete offline kit** above. Extract the ZIP and keep the installers together. Open **Installers → Install Neural Hub**.
3. Choose **All users**. Check the list of apps. If asked, click **Choose Installers Folder…** and select the kit’s **Installers** folder.
4. Choose **Move and Update**. Leave setup open while it checks each app. It installs the rebuilt versions of the editors you already have, then saves the personal copies in a folder named **Previous Suite … .noindex** under `~/Library/Application Support/NeuralHub`. Settings, projects and models stay in their current locations.
5. Choose **Show in Finder** to see the installed apps, or **Open Neural Hub** to launch Hub. Use **Apps** to launch or add an editor. Replace old Dock shortcuts if they still point to your personal copies.

To stay in your home folder, choose **Only me** and update each installed editor through **Apps** after updating Hub. Avoid dragging installed apps between folders. Hub verifies the signed copy at its installed path.

## Start with Neural Hub

1. Quit earlier versions of the suite. Open the ZIP and run **Install Neural Hub**. Pick **All users** or **Only me**, then click **Install**.
2. Select **Open Neural Hub**. Click **Apps** in the sidebar, then **Install** beside the editor you want. If asked, choose **Turn Off Offline Mode and Download**. Hub checks the download and shows its version. Choose **Install** to confirm.
3. Choose **Open** in Apps. You can also launch an editor from the Neural Creative Suite folder you selected.
4. In **Connections**, choose **Connect…** beside a provider, or **Add MCP Server** for your own server.

**For an offline installation**, download the complete kit once and keep **Installers** together. If Hub can’t find it, choose **Choose Folder…** or **Change Folder…** in **Apps** and select that folder. No provider account is required.

**To start with an editor**, run its own installer. If Hub is missing, choose **Install Both** or **Cancel**. The other editors reuse the same Hub.

## Check for updates

In Hub build 13 and later, you’ll see a banner when a newer build of Hub or an installed editor is available. Choose **Review Update** to see it in **Apps**. **Remind Me Tomorrow** defers that build for a day. A newer build can still appear. Hub checks at launch and every six hours while open. Use **Settings → Automatically check for updates** to turn off scheduled checks.

Choose **Neural Hub → Check for Updates…** or open **Apps** and click **Check for Updates**. To use a newer kit or find one you moved, choose **Change Folder…** or **Choose Folder…** and select its **Installers** folder. Save your project and quit the editor before clicking **Update**.

If Apps says **Update Hub first…**, choose it and review the Hub update. After setup, open Hub again and return to **Apps** to install or update the editors. If an older Hub can’t read the kit, run **Install Neural Hub** from the new folder.

When Offline Mode is off, the check includes releases published on the suite website. A check never installs anything automatically. Updating Hub opens its installer and quits Hub, ending the current provider sessions. You can return to **Settings → Offline Mode** at any time.

## What comes with the apps

The installers include the editing engines and their required libraries. You don’t need Homebrew. OVP Studio includes its own FFmpeg and FFprobe. Audacity Studio imports mono and stereo AAC, M4A and Apple Lossless using macOS. It needs a separate compatible FFmpeg runtime for some exports, including M4A. Optional model files and third-party MCP servers have their own setup steps.

## Find help

Choose **Help** in the editor to read its manual or **Neural Hub Help** for setup. Every public Mac installer includes the five searchable manuals inside Neural Hub. The complete kit also has **Installers/Manuals/index.html**, which you can read before installation. Choose **All guides** to switch apps or press **/** to search. Links to GitHub and third-party services require a network connection.

### Ask a question

Choose **Help → Ask…** in the editor. Try “How do I draw curves?” or “How do I do a gradient?” in NeuralVektor, “How do I rotate an image?” in NeuralChroma, “How do I fade out?” in Audacity Studio or “How do I do color grading?” in OVP Studio.

For a walkthrough, choose **Show me** to find the controls. For other questions, Ask can show text directly from the manual. Both work offline. If you installed the first suite release, open **Neural Hub → Apps** and check for updates. The Ask changes are included in NeuralVektor build 13, NeuralChroma build 1.8.1 and Audacity Studio build 16.

For optional highlighting, open **Neural Hub → Local AI**. This kit includes the helper. Keep the `Help Source` folder with the installers for the helper’s source and license notices. The model is a separate 1.1 GB download or a verified copy of your old Studio model. Review its terms, then enable **Use local AI** in each editor you choose. See [model setup and removal](Using%20Neural%20Hub.md#find-the-right-step-with-local-ai).

## Existing installations

**Switching from a locally built copy?** Quit Hub and the editors first. If the local apps are in **Home → Applications → Neural Creative Suite**, move that folder to a backup location in Finder. Keep your projects and Library folders in place. Run the signed installer to create a fresh suite folder. The public Hub uses a separate profile, so check your provider connections and **Local AI** settings again.

If the older Hub can’t read these installers or has no **Local AI** page, quit the suite and open **Install Neural Hub** directly from this kit. Then use **Apps** in the updated Hub to install the matching editors. If an editor has the same version number but different files, check the folder and choose **Reinstall**.

The public Hub stores your settings in `~/Library/Application Support/NeuralHub`. The shared installation folder contains the apps, signed app identities and installer locks. Other copies of the editors may share your editor preferences. If setup finds unrelated files, move those files out of the suite folder or update in place.

### If setup is waiting

Quit each editor and Hub with **⌘Q**. Closing a window may leave the app running. Setup asks an idle service to close automatically. It leaves active work alone. For shared apps, quit the app in other login sessions too. If the previous version predates Hub build 17, setup can wait for five idle minutes and retries automatically for up to ten minutes. Choose **Cancel** to return later. You do not need to stop a background process yourself.

### If an installed app says it isn’t enrolled

An earlier installer could cause macOS to launch the app from a temporary location. Use the latest signed installer for that app, choose its existing location and open it from setup. For a complete move, follow the steps above. Keep your projects and settings. If setup identifies a damaged or unrecognized app, move that copy to a backup folder before retrying.
