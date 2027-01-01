# Neural Creative Suite website

[Visit the site](https://themarco.github.io/NeuralCreativeSuite/) · [Search the manuals](https://themarco.github.io/NeuralCreativeSuite/#guides) · [People and projects](https://themarco.github.io/NeuralCreativeSuite/credits.html)

This directory contains the shared website for Neural Hub and four creative editors. It builds static files that work over HTTPS, inside the Mac kit and directly from Finder. Searches stay on the device. Opening a download, project website or license link on another site requires a network connection.

The Mac walkthroughs and quick reference in the vector, photo and audio manuals come directly from each pinned editor’s authored guide files. The same text is packed into Ask for offline use. When updating a guide, regenerate the editor’s books before advancing its source pin here.

## Build from the suite repository

Run these commands from the repository root with Git and Python 3.11 or newer. The builder uses the Python standard library.

```sh
python3 website/prepare.py
python3 website/build.py
python3 website/verify.py
```

Open `target/site/index.html` or run `python3 -m http.server 8000 --bind 127.0.0.1 --directory target/site`. The first command fetches the exact editor revisions in [sources.json](sources.json) from public repositories into `target/site-inputs/` and builds OVP Studio’s documentation. No compiled editor, API key or model download is needed.

To prepare the same revisions from existing Git checkouts, pass `--local /path/to/repos` to `prepare.py`. The directory must contain the four repository names in the source manifest. Use a fresh `SUITE_INPUTS` directory when changing revisions. Set `SUITE_OUT` to choose another output directory. Use a fresh output directory for distribution.

To work on a manual in place, skip the preparation step and set `SUITE_VIDEO`, `SUITE_IMAGE`, `SUITE_VECTOR` and `SUITE_AUDIO` to the four editor repository roots. Build OVP Studio’s `website/dist` with `python3 website/build.py` in OVP Studio. Refresh the generated image and vector manuals in their own repositories before building the shared site. When this directory has been copied outside the suite repository, set `NEURAL_HUB` to the suite repository root.

## What to edit

- [index.html](index.html), [styles.css](styles.css) and [site.js](site.js) provide the homepage, editor tour, downloads and search.
- [Inside the edit](https://themarco.github.io/NeuralCreativeSuite/film.html) uses [player.html](player.html) on the homepage and the share page. Keep both H.264/AAC MP4 edits in [film](film/) synchronized with the WebVTT captions, transcript and chapter times. Export with the MP4 index at the start for fast playback. The homepage loads the player on demand. The offline manuals omit it. Use the local HTTP server to test captions.
- [reader.py](reader.py), [reader.html](reader.html), [guides.py](guides.py) and the manual styles adapt the four editor manuals and [Hub Help](../docs/NeuralHubHelp.html) to OVP Studio’s reading layout. Preserve original section IDs so existing Help links keep working.
- [credits.html](credits.html) gives credit for individual features and influences. [credits.py](credits.py) reads the upstream credits, translation entries, model manifests and dependency records. It removes contact addresses from the contributor directory. Package entries include indirect and build-time dependencies. Review model author and conversion credits whenever a model source changes.
- [Artwork.md](Artwork.md) describes the suite mark, NeuralChroma aperture, Neural Hub icon and homepage image. Editor artwork, documentation, examples and notices come from their individual projects. The [credits page](https://themarco.github.io/NeuralCreativeSuite/credits.html#records) links the sources and licenses.

The [Mac library credits](mac-libraries.json) record projects found in the packaged apps. When rebuilding the native runtimes, compare OVP Studio’s `NativeOrigins.json` and recipe homepages, NeuralChroma’s bundled dylibs and their package records, and Audacity Studio’s frameworks, worker libraries and Muse dependency recipes. Record only project names, public links and the apps that use them. The builder folds in NeuralVektor’s pinned Mac dependency list automatically.

## Browser sign-in

[neural-hub.json](neural-hub.json) is the public identity of the native Hub client. Its exact HTTPS address is the client ID. Providers retrieve it directly. Each provider has its own loopback path. The browser returns to a temporary port on the computer running Hub. No login response passes through this website. Keep the file public and stable, and keep keys, tokens and secrets out of it.

## Release links

The Mac app reads [macos-updates.json](macos-updates.json) on a requested update check or download with networking enabled. The [Mac release process](../docs/Releasing%20on%20Mac.md) generates one signed record per installer. Copy the generated file without editing it. The broker verifies the signature and constructs the GitHub URL from the suite release tag, editor name and version. It also checks the signed size and SHA-256 before handing an archive to the installer. The site reads the same metadata for download links, sizes and checksums.

The signed downloads live on GitHub Releases. To build the manuals that go inside them, set `SUITE_EMBEDDED=1`. That export links to the published checksums. Build the public site without that variable after the release artifacts are final.

The Windows and Linux suite kits are published under the separate **desktop-v0.2.2** tag. Their exact inputs and release archive digests are in [desktop-sources.json](../scripts/desktop-sources.json) and [desktop-candidate.json](../scripts/desktop-candidate.json). Copy the signed [desktop-updates.json](desktop-updates.json) from the same assembly after both native installation checks pass. Check the kit links, the setup guide, and both public downloads before deploying. See [desktop releases](../docs/Releasing%20on%20Windows%20and%20Linux.md).

Standalone Windows and Linux editor downloads come from their existing per-release JSON records beside this file. Refresh those from the matching public GitHub release. Record each asset's exact public URL, filename, digest, state and byte count. Verify all platforms before changing the public version. Audacity Studio has separate Mac and Windows/Linux versions.

## Verification and publication

[verify.py](verify.py) checks the output, local links, search targets, provider count, contributor credits, release links and sample archive contents. Run the browser checks with Node and Playwright Core plus Chrome, WebKit and Firefox installed locally.

```sh
node website/check.mjs chrome webkit firefox
```

Set `SUITE_PLAYWRIGHT` to the absolute path of an existing Playwright Core module if needed. `SUITE_DIR` selects the built site and `SHOTS` controls the screenshot directory. The checks block external requests and never initiate a download.

The [GitHub Pages workflow](../.github/workflows/website.yml) validates pull requests and publishes the generated site from `main`. Only `target/site` is staged. The Hub application, model files, SDK and local installers are outside this directory. Set `NEURAL_SUITE_GUIDES` to the absolute path of the checked export before running [the Mac builder](../scripts/build-macos.sh) to include the same site in Hub.
