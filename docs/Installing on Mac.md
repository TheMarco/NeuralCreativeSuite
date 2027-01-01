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

Choose **Help** in the editor to read its manual or **Neural Hub Help** for setup. The complete four-editor kit includes all five manuals in Neural Hub. If you see a `Manuals` folder, open `Manuals/index.html` before installing. A standalone build without this folder includes a Hub quick start. Some editor manuals may then open online. Choose **All guides** at the top of a manual to switch apps, or press **/** to search. Links to GitHub and online services need a network connection.

### Ask for a walkthrough

Open **Help → Ask…** in an editor, describe the task, then choose **Show me**. Try “How do I do color grading?” in OVP Studio. The guide points out the controls while you make the changes. It works offline.

For optional highlighting, open **Neural Hub → Local AI**. This kit includes the helper. Keep the `Help Source` folder with the installers for the helper’s source and license notices. The model is a separate 1.1 GB download or a verified copy of your old Studio model. Review its terms, then enable **Use local AI** in each editor you choose. See [model setup and removal](Using%20Neural%20Hub.md#find-the-right-step-with-local-ai).

## Existing installations

If the older Hub can’t read these installers or has no **Local AI** page, quit the suite and open **Install Neural Hub** directly from this kit. Then use **Apps** in the updated Hub to install the matching editors. If an editor has the same version number but different files, check the folder and choose **Reinstall**.

The installer registers this Mac account’s apps automatically. It leaves existing editor releases in place. The suite apps can share editor preferences with other copies. Hub uses its development profile. Previously registered copies of the same editor will give way to the newly installed copy.

If setup asks you to close Hub, quit Hub and the editors and allow up to five minutes for the background service to exit. Run the installer again. If a file is damaged or unrecognized, move the affected copy aside before retrying. Setup won’t replace an unrecognized app. Keep the original installer to restore a removed Hub.
