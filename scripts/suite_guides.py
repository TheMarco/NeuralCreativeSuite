"""Preflight and replace the generated Mac manuals as one directory."""
import argparse
import os
from pathlib import Path
import shutil
import tempfile

PAGES = ("index.html", "credits.html", "assets/manual.css", "assets/manual.js",
         "assets/site.js", "guides/hub/index.html",
         *(f"guides/{app}/manual/index.html" for app in ("video", "audio", "image", "vector")))
TERMS = "LFM-Open-License-v1.0.txt"


def validate(source):
    if source.is_symlink() or any(p.is_symlink() for p in source.rglob("*")):
        raise SystemExit("Use a standalone guide export without symbolic links.")
    for name in PAGES:
        if not (source / name).is_file() or not (source / name).stat().st_size:
            raise SystemExit(f"Missing {name}. Build all five manuals and set NEURAL_SUITE_GUIDES.")
    terms = source / "assets" / TERMS
    if not terms.is_file() or terms.read_bytes() != (Path(__file__).resolve().parents[1] /
                                                    "licenses/help" / TERMS).read_bytes():
        raise SystemExit("Rebuild the suite manuals with the current local AI notices.")


def preflight(resources, source):
    dest = resources / "SuiteGuides"
    if dest.is_symlink() or (dest.exists() and not dest.is_dir()):
        raise SystemExit("Unexpected manual destination in the Hub build.")
    if source is None:
        if dest.exists():
            raise SystemExit("Set NEURAL_SUITE_GUIDES to refresh the existing manuals or build in a new folder.")
        return
    validate(source)
    if dest.resolve().is_relative_to(source.resolve()) or source.resolve().is_relative_to(dest.resolve()):
        raise SystemExit("Keep the guide export separate from the Hub bundle.")

def stage(resources, source):
    preflight(resources, source)
    if source is None:
        return
    dest = resources / "SuiteGuides"
    with tempfile.TemporaryDirectory(dir=resources) as directory:
        incoming = Path(directory) / "new"
        previous = Path(directory) / "old"
        shutil.copytree(source, incoming, symlinks=True, copy_function=shutil.copyfile)
        validate(incoming)
        if dest.exists():
            dest.rename(previous)
        try:
            incoming.rename(dest)
        except OSError:
            if previous.exists():
                previous.rename(dest)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--stage", type=Path, metavar="RESOURCES")
    mode.add_argument("--preflight", type=Path, metavar="RESOURCES")
    args = parser.parse_args()
    root = os.environ.get("NEURAL_SUITE_GUIDES")
    source = Path(root) if root else None
    if args.stage:
        stage(args.stage, source)
    else:
        if args.preflight:
            preflight(args.preflight, source)
        elif source is not None:
            validate(source)
        else:
            parser.error("Build the five manuals and set NEURAL_SUITE_GUIDES to the site directory.")
        if source is not None:
            print(source.resolve())
