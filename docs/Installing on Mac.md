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

## Install an app

1. Quit earlier versions of the suite. Open **Install** for the editor you want. You can also install **Neural Hub** on its own.
2. If you see **Install Both**, the editor needs the included copy of Neural Hub. Select **Install Both** to continue, or **Cancel** to exit without installing either app.
3. Later installers reuse the same compatible Hub. Select **Open** to start the editor. Find the installed apps in **Finder → Go → Home → Applications → Neural Creative Suite**.
4. In **Neural Hub → Connections**, choose **Connect…** beside a provider, or **Add MCP Server** to set up a custom server. Installation works offline and requires no provider accounts.

## Find help

Choose **Help** in the editor to read its manual or **Neural Hub Help** for setup. The complete Mac kit includes the five manuals in Neural Hub. You can also open `Manuals/index.html` in the Mac kit before installing. Choose **All guides** at the top of a manual to switch apps, or press **/** to search. Links to GitHub and online services need a network connection.

### Ask for a walkthrough

Open **Help → Ask…** in an editor, describe the task, then choose **Show me**. Try “How do I do color grading?” in OVP Studio. The guide points out the controls while you make the changes. It works offline.

For optional highlighting, open **Neural Hub → Local AI**. This kit includes the helper. The model is a separate 1.1 GB download or a verified copy of your old Studio model. Review its terms, then enable **Use local AI** in each editor you choose. See [model setup and removal](Using%20Neural%20Hub.md#find-the-right-step-with-local-ai).

## Existing installations

The installer registers this Mac account’s apps automatically. It leaves existing editor releases in place. The suite apps can share editor preferences with other copies. Hub uses its development profile. Previously registered copies of the same editor will give way to the newly installed copy.

If setup asks you to close Hub, quit Hub and the editors and allow up to five minutes for the background service to exit. Run the installer again. If a file is damaged or unrecognized, move the affected copy aside before retrying. Setup won’t replace an unrecognized app. Keep the original installer to restore a removed Hub.
