"""Reject newly introduced provider transports in editor and manager code.

The reviewed baselines retain the old transports when switching versions. Inspect
only additions since those commits, including untracked source files. Never
print the matching text, which may be sensitive.
"""
from pathlib import Path
import argparse
import re
import subprocess

BASES = {
    "chroma": ("537057331dcad80c995e31688fe74a23e2826d60", ["modernization/desktop/src", "modernization/desktop/src-tauri/src", "modernization/macos"]),
    "vektor": ("ce78b1332184776166010bd14e2221c6393c5124", ["studio/desktop/src", "studio/desktop/src-tauri/src", "studio/engine", "studio/mac"]),
    "audacity": ("ab18e7d905f44d84bcb99f4f9744395cae37b69e", ["desktop/ui", "desktop/src-tauri/src", "swiftui/app/Sources"]),
    "ovp": ("790c826bb51128ec166d9adf19cb56279b9d60a2", ["apps/desktop/src", "apps/desktop/src-tauri/src", "apps/macos/Sources"]),
}
SOURCES = {".swift", ".rs", ".js", ".mjs", ".ts", ".tsx", ".jsx", ".html"}
PATTERNS = re.compile(r"\b(?:reqwest|ureq|EventSource|URLSession|StdioClientTransport|SSEClientTransport|StreamableHTTPClientTransport)\b|\bfetch\s*\(|https?://[^\s\"']*(?:/mcp\b|api\.|googleapis\.com|recraft\.ai|fal\.run|elevenlabs\.io)|[\x22'](?:tools/call|tools/list|resources/read)[\x22']", re.I)
# Tests have private fixtures. Existing inbound agent servers and model
# clients are grandfathered only at the exact reviewed revision above.
def source(p):
    return (p.suffix in SOURCES and not {"node_modules", "test", "tests", "__tests__", "Tests", "target", "dist", ".build"} & set(p.parts)
            and not re.search(r"\.(?:test|spec)\.", p.name))

def added(root, base, dirs):
    def git(*args):
        return subprocess.check_output(["git", "-C", str(root), *args]).decode()
    for line in git("diff", "--no-ext-diff", "--no-textconv", "-U0", base, "--", *dirs).splitlines():
        if line.startswith("+++ b/"):
            name = Path(line[6:])
        elif line.startswith("+") and not line.startswith("+++") and source(name):
            yield name, line[1:]
    for f in git("ls-files", "--others", "--exclude-standard", "-z", "--", *dirs).split("\0"):
        if f and source(Path(f)) and not (root / f).is_symlink():
            for line in (root / f).read_text(encoding="utf-8").splitlines():
                yield Path(f), line

# These exact cases dispatch inbound requests from the approved local
# client. Retain the original baseline for every other line, including new
# provider calls in the same files. Reviewed at NeuralChroma ba5160f.
CHROMA_INBOUND = {
    ("modernization/macos/MCPTransport.swift", 'case "tools/list": result = ["tools": CanvasMCP.tools]'),
    ("modernization/macos/MCPTransport.swift", 'case "tools/call":'),
    ("modernization/macos/LocalAgent.swift", 'let id = request["id"], request["method"] as? String == "tools/call",'),
}

def audit(lines, editor=None):
    return {str(name) for name, line in lines if PATTERNS.search(line)
            and not (editor == "chroma" and (str(name), line.strip()) in CHROMA_INBOUND)}

def main():
    parser = argparse.ArgumentParser()
    for name in BASES:
        parser.add_argument("--" + name, type=Path)
    args = parser.parse_args()
    files = [p for folder in ["apps/macos", "apps/manager/src", "apps/manager/ui", "bindings"] for p in Path(folder).rglob("*") if p.is_file() and source(p)]
    issues = audit((p, line) for p in files for line in p.read_text(encoding="utf-8").splitlines())
    for name, (base, dirs) in BASES.items():
        root = getattr(args, name)
        if root:
            issues.update(audit(added(root, base, dirs), name))
    if issues:
        raise SystemExit("Review new transport references in " + ", ".join(sorted(issues)))
    print("No new external transports in checked surfaces.")
if __name__ == "__main__":
    main()
