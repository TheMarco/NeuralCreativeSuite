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
