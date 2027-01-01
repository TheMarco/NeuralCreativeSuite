# Publishing the Windows and Linux suite

These instructions cover the x86-64 suite kits. [The Mac release](Releasing%20on%20Mac.md) uses a separate installer, update list and build series. Standalone editors also have their own release channels. [Local desktop test kits](Desktop%20testing.md) use development keys and a separate profile.

## Choose the inputs

1. Compare the proposed source revisions with the previous public kits. Check the README, release notes, website, manuals, setup instructions, examples, screenshots, developer and MCP guides, languages, acknowledgements and licenses for all affected products. Regenerate each editor’s offline material before compiling it. Preserve the requirements for earlier releases.
2. Review native dependencies, any changes in source locations, optional models and terms. Compare the shipped notice files with the linked libraries. Keep engine notices in **licenses/desktop/audacity** in sync with the exact engine build. Check the license archive that NeuralChroma stages with its worker. Reconcile the Ubuntu package lists with **scripts/ubuntu-runtime.txt** and the command in **docs/Desktop installation.md**.
3. Build the Hub and SDK with **Public desktop inputs**. Each editor’s **Suite packages** workflow builds against a reviewed SDK revision. Use only trusted pushes to the release branches in the five source repositories. Review the workflow sources and actions at those commits. Require both native jobs to pass for every input.
4. For each package in [desktop-sources.json](../scripts/desktop-sources.json), record the repository, full source and SDK commits, workflow run, app version, monotonically increasing build number for that version, and each artifact ID and SHA-256 digest from GitHub. Verify the run’s repository, event and head SHA. Download the original artifact ZIPs from the Actions API into `INPUTS/<run>/<role>-Windows.zip` and `INPUTS/<run>/<role>-Linux.zip`. Keep the JSON and tar.gz inside the original ZIP. Preserve the pinned revisions under durable source tags before publishing.

## Assemble and verify

Use the release Mac with the existing Keychain signing identity, Python 3.11 or later, Swift and OpenSSL 3 or later. The private key stays in Keychain. Set the release identifiers and versions in the publisher, documentation, site and checks together.

```sh
python3 -B scripts/desktop_publish.py "$INPUTS" "$NEW_OUTPUT"
```

The output directory must be new. Fetch the pinned Hub input commit into the signing checkout. The publisher compares its helper source and notices with the files in the working tree and includes the helper, build files and pinned inference library source. Staging verifies the pinned digests, platform, public key, application identities and help notices. The signing helper creates a manifest for each package and a release-list entry per platform. The publisher independently checks each signature and file hash. Review the archive inventory and **Sources.md**. Do not include private keys, test credentials, local profiles or model weights.

## Test the actual downloads

1. Create a draft **desktop-v0.2.2** release in TheMarco/NeuralCreativeSuite. Upload both archives and **SHA256SUMS** from the same assembly. Compare the remote file sizes and digests with the local files.
2. Record the two numeric asset IDs, names, sizes and SHA-256 digests in [desktop-candidate.json](../scripts/desktop-candidate.json). Push the reviewed candidate to **codex/publish-desktop**. The **Signed desktop installation** workflow retrieves these exact assets. Only the download job has the permission needed to read draft assets. The installer jobs have read access and disposable profiles.
3. Require setup from the extracted archive, the Hub control checks, installed file verification, each editor’s Hub handshake, rejection of each loose copy and checks of the native tools. Keep a record of actual test scope. These checks use no provider accounts. If a payload changes, rebuild and sign it, update the draft assets and candidate pins, and repeat the native checks.
4. Once both systems pass, copy **desktop-updates.json** from the verified assembly to **website/**. Build the public site, run the [site checks](../website/README.md) and review each OS selector, download link, setup guide and update record. Confirm that the two kits remain separate from the individual editor downloads.

## Publish

Tag the exact reviewed suite commit. Publish the tested draft without changing the Mac release tag or replacing the standalone channels. Download both public installers and the checksum file without credentials and verify their bytes against the accepted candidates. Deploy the same website from **main**. Verify the live landing page, setup guide, film and signed update lists over HTTPS, including the final installer links. For a correction, increment the affected builds and create a new release so existing checksums remain valid.
