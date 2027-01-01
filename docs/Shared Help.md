# Shared help for editors

A beginner should be able to ask “How do I make just these words quieter?”, find the waveform, hear the result and undo a change. The answer should still appear if the computer has no network connection or the Hub process is stopped.

## How an answer works

1. The editor ships the manual for its own controls. It supplies the library with a question, a short set of facts such as “there’s a selection,” and a fresh document generation. Names, paths, media and transcript data stay out of the request.
2. [neural-help](../crates/neural-help/src/lib.rs) ranks the headings, alternative phrasings, glossary terms and instructions inside the editor process. It returns the published words in their intended order. A miss offers the lesson list.
3. The editor shows the answer immediately. The optional local model can select a passage to emphasize within that one answer. The model receives the question as typed, so users should leave private details out. It has no way to insert text, open a control, skip a prerequisite or choose a command.
4. When the reader chooses **Show me**, the editor uses its own list of destinations. It reveals the relevant control, explains what to do, shows how to tell if it worked and leaves the edit to the reader. The host rechecks readiness as the selection changes.
5. A follow-up such as “Where is that?” can reuse a bookmark from this document, app, language, platform, version and content revision. An explicit question about another tool starts a new lookup. Closing the conversation clears its state.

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

Read [licenses and source requirements](../licenses/help/README.md) before packaging. Never bundle a GGUF. The development Mac pilot builds and signs the helper in Hub. For a standalone development broker, build `neural-hubd` first, then run `python3 scripts/help_runtime.py --install target/debug target/help-notices` before interactive enrollment. Install CMake, Ninja and a C++17 compiler. Set `HUB_LLAMA_ARCHIVE` for an offline build using the pinned source.

```sh
cargo test --locked -p neural-hubd
# Optional. Set HUB_TEST_GGUF and HUB_TEST_HELPER to an existing licensed
# file and the newly built helper. The test never contacts the network.
cargo test --locked -p neural-hubd -- --ignored
# On macOS, exercise the Swift and C interfaces, cancellation and revocation
# with separate enrolled processes in a disposable profile.
scripts/check-help-macos.sh
```
