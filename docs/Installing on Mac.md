# Install on this Mac

The Mac installers use ad hoc signatures and have not been notarized. Keep your existing apps and work with copies of your projects.

These builds require a Mac with Apple silicon. Check the macOS version in **Apple menu → About This Mac**.

| App | Version | Minimum macOS |
| --- | --- | --- |
| Neural Hub | 0.2.0 | 14 |
| Audacity Studio | 4.2.0 | 14 |
| NeuralChroma Mac | 1.8.0 | 15 |
| NeuralVektor | 1.2.0 | 27 |
| OVP Studio | 0.10.0 | 27 |

## Start with Neural Hub

1. Quit earlier versions of the suite. Keep the **Installers** folder together and open **Install Neural Hub**.
2. Select **Open Neural Hub**. Click **Apps** in the sidebar, then **Install** beside the editor you want. Review its version and location and confirm. Installation works offline without a provider account.
3. Choose **Open** in Apps. Installed apps also appear in **Finder → Go → Home → Applications → Neural Creative Suite**.
4. In **Connections**, choose **Connect…** beside a provider, or **Add MCP Server** for your own server.

You can also start with any editor’s installer. If it needs Hub, choose **Install Both** or **Cancel**. The other editors reuse the same Hub.

## Check for updates

Choose **Neural Hub → Check for Updates…** or open **Apps** and click **Check for Updates**. To use a newer kit or find one you moved, choose **Change Folder…** or **Choose Folder…** and select its **Installers** folder. Save your project and quit the editor before clicking **Update**.

If Apps says **Update Hub first…**, choose it and review the Hub update. After setup, open Hub again and return to **Apps** to install or update the editors. If an older Hub can’t read the kit, run **Install Neural Hub** from the new folder.

The check reads the selected folder. When Offline Mode is off, it also checks the suite website for compatible releases. Public downloads still run independently. The integrated installers are local. A Hub update opens its installer and quits Hub, ending the current provider sessions.

## What comes with the apps

The installers include the editing engines and their required libraries. You don’t need Homebrew. OVP Studio includes its own FFmpeg and FFprobe. Audacity Studio imports mono and stereo AAC, M4A and Apple Lossless using macOS. It needs a separate compatible FFmpeg runtime for some exports, including M4A. Optional model files and third-party MCP servers have their own setup steps.

## Find help

Choose **Help** in the editor to read its manual or **Neural Hub Help** for setup. The complete Mac kit includes the five manuals in Neural Hub. You can also open `Manuals/index.html` in the Mac kit before installing. Choose **All guides** at the top of a manual to switch apps, or press **/** to search. Links to GitHub and online services need a network connection.

You can read and search the manuals without downloading a model. If Hub has a **Local AI** page, the four editors in that kit can share one optional model. In an editor, choose **Help → Ask…** and then **Show me** to follow the steps.

## Existing installations

The installer registers this Mac account’s apps automatically. It leaves existing editor releases in place. The suite apps can share editor preferences with other copies. Hub uses its development profile. Previously registered copies of the same editor will give way to the newly installed copy.

If setup asks you to close Hub, quit Hub and the editors and allow up to five minutes for the background service to exit. Run the installer again. If a file is damaged or unrecognized, move the affected copy aside before retrying. Setup won’t replace an unrecognized app. Keep the original installer to restore a removed Hub.
