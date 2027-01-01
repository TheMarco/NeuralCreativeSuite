"""Build disposable, non-user question vectors with OVP Studio's real manual ABI."""
import ctypes
import json
from pathlib import Path
import sys


def main(studio, library):
    ffi = ctypes.CDLL(library)
    ffi.ovp_help_request_json.argtypes = [ctypes.c_char_p]
    ffi.ovp_help_request_json.restype = ctypes.c_void_p
    ffi.ovp_string_free.argtypes = [ctypes.c_void_p]
    ffi.ovp_string_free.restype = None

    def ask(text, enabled):
        query = {"action": "ask", "question": {"text": text, "useModel": enabled}}
        raw = ffi.ovp_help_request_json(json.dumps(query).encode())
        if not raw:
            raise RuntimeError("Missing ABI response")
        try:
            reply = json.loads(ctypes.string_at(raw))
        finally:
            ffi.ovp_string_free(raw)
        assert reply["ok"]
        return reply["data"]

    fixtures = Path(studio) / "crates/ovp-help/tests/answers.tsv"
    vectors = []
    for line in fixtures.read_text().splitlines():
        topic, expected, text = line.split("\t")
        manual, enabled = ask(text, False), ask(text, True)
        selection = enabled.pop("selection", None)
        assert manual == enabled and manual["source"]["id"] == topic, text
        content = manual["excerpts"] + [x["instructions"] for x in manual["scopes"]]
        assert expected.lower() in " ".join(content).lower(), text
        if selection:
            assert topic != "agent-recovery" and len(manual["excerpts"]) > 1
            assert selection == {"question": text, "candidates": manual["excerpts"]}
            vectors.append(selection)
    assert vectors
    print(f"Studio passed {len(fixtures.read_text().splitlines())} checks with and without AI. "
          f"{len(vectors)} answers have multiple eligible passages.", file=sys.stderr)
    print(json.dumps(vectors))


if __name__ == "__main__":
    main(*sys.argv[1:])
