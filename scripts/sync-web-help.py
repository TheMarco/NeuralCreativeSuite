"""Verify or pin the portable Neural Hub help UI in a standalone editor."""
from argparse import ArgumentParser
from pathlib import Path

parser = ArgumentParser(description=__doc__)
parser.add_argument("editor", type=Path)
parser.add_argument("--write", action="store_true")
args = parser.parse_args()
base = args.editor.resolve(strict=True)
source = Path(__file__).resolve().parents[1] / "bindings/web"
destinations = [
    ("apps/desktop", "src"),
    ("studio/desktop", "src"),
    ("modernization/desktop", "src"),
    ("desktop", "ui"),
]
locations = [base / path / code / "neuralHelp" for path, code in destinations
             if (base / path / "src-tauri/src/neural_hub.rs").is_file()]
if len(locations) != 1:
    parser.error("Expected one supported editor")
target = locations[0]
if target.resolve() != target:
    parser.error("Unexpected symlink in editor")
files = [source / "localHelp.js", source / "localHelp.d.ts"]
if not (base / "crates/ovp-help").is_dir():
    files.extend(source / name for name in ("guide.js", "guide.d.ts"))
    if target.parent.name == "src":
        files.append(source / "useEditorGuide.ts")
for file in files:
    copy = target / file.name
    if copy.is_symlink():
        parser.error("Unexpected symlink in web binding")
    if args.write:
        target.mkdir(exist_ok=True)
        copy.write_bytes(file.read_bytes())
    if not copy.is_file() or copy.read_bytes() != file.read_bytes():
        raise SystemExit(f"Out of date Hub binding: {copy}")
print(f"Checked {len(files)} portable help bindings in {target}")
