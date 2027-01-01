# Shared help for editors

A beginner should be able to ask “How do I make just these words quieter?”, find the waveform, hear the result and undo a change. The answer should still appear if the computer has no network connection or the Hub process is stopped.

## How an answer works

1. The editor ships the manual for its own controls. It supplies the library with a question, a short set of facts such as “there’s a selection,” and a fresh document generation. Names, paths, media and transcript data stay out of the request.
2. [neural-help](../crates/neural-help/src/lib.rs) ranks the headings, alternative phrasings, glossary terms and instructions inside the editor process. It returns the published words in their intended order. A miss offers the lesson list.
3. The editor shows the answer immediately. The optional local model can select a passage to emphasize within that one answer. The model receives the question as typed, so users should leave private details out. It has no way to insert text, open a control, skip a prerequisite or choose a command.
4. When the reader chooses **Show me**, the editor uses its own list of destinations. It reveals the relevant control, explains what to do, shows how to tell if it worked and leaves the edit to the reader. The host rechecks readiness as the selection changes.
5. A follow-up such as “Where is that?” can reuse a bookmark from this document, app, language, platform, version and content revision. An explicit question about another tool starts a new lookup. Closing the conversation clears its state.

### Teaching a step

Keep navigation separate from reading. A unique match to a step’s authored highlight phrases can emphasize that step immediately. If the wording points to several steps, keep the normal reading order and let the optional local model suggest a passage when eligible. A highlight never advances the guide, bypasses a prerequisite or runs a command.

Authors supply a plain-language action, an explanation and a recovery tip. **Stuck?** and the matching follow-up share the tip. If a required selection is missing, the editor explains what to select first. **Show** (Mac) and **Show step** (portable) resolve through the editor’s registered targets. A document switch invalidates the bookmark. Studio uses its own control tips with per-step overrides for different uses of a shared control.

Keep ordinary-language examples in the app’s question fixtures and shared expressions in `scripts/common-phrases.json`. Verify both platform books and exercise a blocked step, recovery and completion in the editor. Evaluate the displayed instructions as well as routing. Finding the right lesson can still leave a beginner stuck if the final action is missing.

## Adding a lesson

Use [the small audio example](../crates/neural-help/tests/contract.rs) to see the two input documents. The editor owns the registry of target names and boolean flags. The author supplies a versioned book, ordered steps, the earliest way to satisfy each unmet prerequisite, and examples in the user's words. Include one sentence about the outcome and a safe way back. Each book is tied to the exact host version. Change the revision when the content changes.

`Book::load` validates every destination and flag before lookup. `Book::ask` returns a manual answer. `answer.bookmark.index` identifies the guide step. `answer.focus` only suggests a reading highlight. Opening the guide uses the former. Resolve it again whenever the user's context changes. A missing prerequisite points to **Get ready**. A range disappearing must withdraw advice that assumes the range exists.

OVP Studio retains its richer lesson format, manual compiler, ambiguous editing choices and platform rules. Its standalone build pins the same Rust source for ranking, follow-up recognition and bounded passage selection.

```sh
cargo test --locked -p neural-help
python3 scripts/sync-help.py /path/to/OVP-Studio
```

Add `--write` to refresh the checked-in copy after reviewing an upstream change. Test changes to the common algorithms against Studio's retrieval and answer fixtures as well as the individual editor books.

The shared library incorporates portions of OVP Studio's search and follow-up implementation. Its [GPL-3.0-or-later source license](../crates/neural-help/LICENSE) covers those files. The optional model has separate terms.

## One optional installation in Neural Hub

The broker starts on demand. The manager shows Liquid AI’s terms, the download size and the affected editors. Downloading requires network access in Hub. **Copy from OVP Studio** reads only the old pinned installation and works in Offline Mode. Both paths require a fresh acceptance of the bundled terms. Hub stages the file in the user’s private profile and checks the full byte count, digest and license. It leaves the old installation untouched. Keep enough room for both copies.

Each editor defaults to the manual. When a user switches on local AI in an editor, the broker records the editor, the exact model and terms revision, and a yes/no choice. Users can turn it off there, revoke individual editors in Hub or remove the shared copy. Removal revokes all editors. A reinstall requires fresh choices.

### Protocol 1.0, feature `help.select.v1`

Use the native SDK's restricted facade from a worker, or `HubHelpClient` in Swift. The authenticated peer supplies the role. An editor never passes an app ID, file path, provider or model prompt. Negotiation and an affirmative `help.status` precede transmission of any question.

| Operation | Caller | Purpose |
| --- | --- | --- |
| `manager.open` with `{"view":"help"}` | Editor | Show model settings without changing them. |
| `help.status`, `help.access` | Editor | Check readiness or set that editor’s explicit preference. |
| `help.select` | Enabled editor | Submit a question up to 2,048 UTF-8 bytes and 1–23 excerpts from one manual section. The complete helper input must fit 32,768 bytes including path and instructions. |
| `help.result`, `help.cancel` | Same session | Read or cancel one private handle. Other sessions see an expired handle. Only a ready result carries a zero-based choice. |
| `help.info`, `help.install`, `help.stop` | Manager | Show terms, start a verified copy or download, and cancel it. Returning to Offline Mode stops an active download. |
| `help.revoke`, `help.remove` | Manager | Disable one editor or confirm removal against the current list of enabled editors. |

The broker holds one slot per editor and serves them in arrival order. Every inference rechecks the model and enrolled helper. A short-lived process accepts a private pipe, emits one letter and exits. No prompt goes into the provider ledger, logs or diagnostics. A disconnect drops its question. Late, malformed, denied and failed replies leave the manual available.

### Build and test the optional helper

Read [licenses and source requirements](../licenses/help/README.md) before packaging. Never bundle a GGUF. The development Mac kit builds and signs the helper in Hub. For a standalone development broker, build `neural-hubd` first, then run `python3 scripts/help_runtime.py --install target/debug target/help-notices` before interactive enrollment. Install CMake, Ninja and a C++17 compiler. Set `HUB_LLAMA_ARCHIVE` for an offline build using the pinned source.

```sh
cargo test --locked -p neural-hubd
# Optional tests with a licensed file already on disk.
# Build the helper above and point these commands at that file.
export HUB_TEST_GGUF="/path/to/LFM3-1.7B-Q4_K_M.gguf"
export HUB_TEST_HELPER="$PWD/target/help-runtime/neural-help-model"
cargo test --locked -p neural-hubd -- --ignored
# On macOS, exercise the Swift and C interfaces, cancellation and revocation
# with separate enrolled processes in a disposable profile.
# For the full question run, point to each editor checkout. Build OVP Studio's
# debug libovp_engine.dylib first, or set HUB_TEST_ENGINE to its path.
HUB_TEST_CHROMA="$C" HUB_TEST_VEKTOR="$V" HUB_TEST_AUDACITY="$A" \
  HUB_TEST_STUDIO="$O" scripts/check-help-macos.sh
```

The four paths are optional. Supply all four to exercise the actual question sets. Before starting the broker, the test checks the two platform books for each SDK editor through the native reader. It verifies that a miss gives the lesson list, that the first step stays first and that only the authored passages are eligible. The Studio engine separately checks the same manual replies with highlighting enabled and disabled.

The test then uses separate enrolled client processes against a single local helper. Each client starts with highlighting off, opts in and checks a different expected passage. All configured question sets run together. Identical prompt and passage combinations within a book pair run once. These checks catch invalid choices, lost requests and cross-client interference. They do not judge whether every valid passage is the most helpful one. The manager revokes one editor and checks that the others keep their choices. All documents and questions are fixtures.

## Integrating a guide in an editor

A lesson has three sources in the editor's `guides/` directory.

* `controls.json` lists the stable `targets` and permitted boolean `flags`. A target names a control. A flag tells us whether the user has something they need, such as selected audio. Keep document identity in the host.
* `lessons.json` contains `requirements` and `topics` in the [fixture format](../scripts/help-fixture/book.json). Write the visible label, one thing to do, what to look or listen for and a way to recover. Put prerequisite keys in the order the user would satisfy them. A reader without a selection can read the whole lesson. The live guide points to the first missing prerequisite.
* `questions.json` maps each topic ID to real beginner questions the search must answer. The key `-` covers unrelated questions that should show the catalog instead. Keep at least one question per lesson that doesn't repeat its title.

For a label, instruction, target or whole group of steps that differs between builds, supply `{"mac": ..., "portable": ...}` in place of its value. A platform-specific `null` in an array omits that entry. The compiler checks the editor version, generates an independent revision for each catalog, exercises search and visits every step and prerequisite before embedding the books. Check in the generated files. A source build never fetches a manual.

```sh
python3 scripts/sync-guides.py /path/to/editor --write
python3 scripts/sync-guides.py /path/to/editor
```

### SwiftUI

Build the SDK with `scripts/sdk.sh` and set `NEURAL_HUB_SDK` to the printed directory. Keep one [GuideSession](../bindings/swift/GuideSession.swift) for the workspace, initialized with the editor name and the generated `EditorGuide.registry` and `EditorGuide.book`. Present `open()` from the Help menu and an accessible button. Put `.guidedHelp(session, document: currentID, flags: ready)` on the workspace. Give each actual control a `.guideTarget("name")`. Include the label in the target when it sits next to a slider.

The SDK includes a local Rust reader. Once linked, the reader and step cards work without a running Hub. The native hosts can also compile without this SDK for older standalone build workflows. Those builds keep their existing help surfaces.

If the host defines its own `CommandGroup(replacing: .help)`, put `HubConnectionCommands()` **after** that group. Otherwise, use `HubConnectionCommands(manual: .chroma)` with the matching editor ID and put the Ask button in a subsequent `CommandGroup(before: .help)`. SwiftUI discards earlier additions to a group when it replaces it. Keep exactly one editor manual with Command-?, one Ask command and one Neural Hub Help item.

### Tauri

Register `guide_commands::guide_query` and `guide_commands::hub_help`. Vendor `neural-help` as a path dependency. The first command reads only the compiled book. Only the second uses the optional SDK and it accepts the bundled editor window only. Pin the [web guide](../bindings/web/guide.js) with the same command as the book. Use one `createGuide` instance per window. Provide the manual and Hub callbacks, call `update` on context changes, call `open` from a visible button, and `dispose` on teardown. Use `data-guide` or a host-supplied resolver for existing controls. Keep capture-phase keyboard shortcuts out of the help surface.

Both hosts may reveal a panel in response to an explicit guide request. Keep the list fixed in code. Never click the destination, select media, change a setting, open a file chooser or run an edit from a guide. For actions that consume their own selection, the host can call `completed(target)` immediately after a successful edit. Only a matching, ready step advances. A cancelled dialog or a lost selection alone cannot advance a guide. The reader shows at most eight turns. Opening a topic to read it keeps the first step available. A failed search can resume an active guide. A document change clears the conversation and invalidates pending lookups and model replies.

The shared card sits beside a control when space permits. A large canvas or waveform can leave no open side. In that case **Move tip** swaps corners so the user can reach the hidden area without leaving the current step. A new destination resets the position. Studio keeps its existing guide hosts inside the relevant panel or directly above the grading controls and timeline.

React hosts use [useEditorGuide](../bindings/web/useEditorGuide.ts). A host with a command that consumes its selection can supply a stable React ref in `reference`. Check that the command succeeded on the same document before calling `reference.current?.completed(target)`. For example, NeuralVektor advances only if the engine accepts Group and increments the artwork revision. A refused attempt leaves the guide in place.

### Checks for a shared change

```sh
scripts/sdk.sh
scripts/check-help-menu-macos.sh
scripts/check-guides-macos.sh
# Use Node with playwright-core on its module path.
python3 scripts/check-guides-web.py /path/to/chromium
# Optional second engine when the matching WebKit runtime is available.
python3 scripts/check-guides-web.py webkit
```

The Mac test uses the SwiftUI host and local Rust lookup. The browser fixture uses Rust-generated replies, an in-memory broker and a real browser. The tests cover no-match recovery, prerequisites, follow-ups, stale replies, document switches and card placement. Run each editor's guide check against its own source and verify its actual controls as well. Studio pins the library with `scripts/sync-help.py` and its web controls with `scripts/sync-web-help.py`.
