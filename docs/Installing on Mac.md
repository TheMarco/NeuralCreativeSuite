# Install on this Mac

[Download Neural Hub](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.2/Install-Neural-Hub-0.2.0-macOS-arm64.zip) · [Complete offline kit](https://github.com/TheMarco/NeuralCreativeSuite/releases/download/v0.2.2/Neural-Creative-Suite-0.2.2-macOS-arm64.zip) · [Release notes and SHA-256 checksums](https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/v0.2.2)

Public installers from Neural Creative Suite are signed with Developer ID and notarized by Apple. Keep project backups when switching versions. A kit you compile yourself uses separate development signatures and a separate Hub profile.

These builds require a Mac with Apple silicon. Check the macOS version in **Apple menu → About This Mac**.

| App | Version | Minimum macOS |
| --- | --- | --- |
| Neural Hub | 0.2.0 build 16 | 14 |
| Audacity Studio | 4.2.0 | 14 |
| NeuralChroma Mac | 1.8.0 | 15 |
| NeuralVektor | 1.2.0 | 27 |
| OVP Studio | 0.10.0 | 27 |

## Updating from Suite 0.2.1

Only Hub has changed. Save your work and quit the editors. In Hub, choose **Apps → Check for Updates** with Offline Mode off, or quit Hub and run **Install Neural Hub** from the new kit. Open Hub and sign in again to any services you use. You can keep your existing editor installations.

## Start with Neural Hub

1. Quit earlier versions of the suite. Open the ZIP and run **Install Neural Hub** from the **Installers** folder.
2. Select **Open Neural Hub**. Click **Apps** in the sidebar, then **Install** beside the editor you want. If asked, choose **Turn Off Offline Mode and Download**. Hub checks the download and shows its version. Choose **Install** to confirm.
3. Choose **Open** in Apps. Installed apps also appear in **Finder → Go → Home → Applications → Neural Creative Suite**.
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

Setup registers this Mac account’s apps automatically. It leaves other copies of the editors in place. Copies can share editor preferences. The public Hub stores its settings in **~/Library/Application Support/NeuralHub**. If an earlier development kit occupies **~/Applications/Neural Creative Suite**, quit those apps and move that folder to a backup location before installing the public suite.

If setup asks you to close Hub, save your projects and quit each editor and Neural Hub with **⌘Q**. Closing a window can leave the app running. The service can stay active for up to five minutes after the last app quits. Leave the installer open and choose **Try Again** once the service has stopped. If a file is damaged or unrecognized, move the affected copy aside before retrying. Setup won’t replace an unrecognized app. Keep the original installer to restore a removed Hub.
