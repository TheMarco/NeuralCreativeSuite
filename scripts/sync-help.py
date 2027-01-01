"""Pin the shared offline library in editors that also build without a Hub SDK."""
from argparse import ArgumentParser
from pathlib import Path
from shutil import copyfile

root = Path(__file__).resolve().parents[1]
source = root / "crates/neural-help"
parser = ArgumentParser(description=__doc__)
parser.add_argument("editor", type=Path, help="editor repository root")
parser.add_argument("--write", action="store_true", help="refresh the checked-in source")
args = parser.parse_args()
target = args.editor.resolve() / "crates/neural-help"
if not (args.editor / "crates/ovp-help").is_dir() or target == source or target.is_symlink():
    parser.error("expected the OVP Studio source tree")
files = [source / "Cargo.toml", source / "LICENSE", *sorted((source / "src").glob("*.rs"))]
drift = []
for path in files:
    out = target / path.relative_to(source)
    if out.is_symlink() or out.parent.is_symlink():
        parser.error("unexpected link in vendored source")
    if args.write:
        out.parent.mkdir(exist_ok=True, parents=True)
        copyfile(path, out)
    if not out.is_file() or out.read_bytes() != path.read_bytes():
        drift.append(str(out))
expected = {target / path.relative_to(source) for path in files}
drift += [str(f) for f in target.rglob("*") if f.is_file() and f not in expected]
if drift:
    raise SystemExit("Offline help differs from the Hub source\n" + "\n".join(drift))
print(f"Verified {len(files)} offline library files in {args.editor.name}")
