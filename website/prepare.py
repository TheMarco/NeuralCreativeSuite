#!/usr/bin/env python3
"""Prepare only the pinned editor sources needed to build the suite website."""
from pathlib import Path
import argparse
import json
import os
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = Path(os.environ.get("NEURAL_HUB", HERE.parent))
BASE = Path(os.environ.get("SUITE_INPUTS", ROOT / "target/site-inputs")).resolve()

# Keep large editor trees and unneeded media out of the publication job. OVP
# generates its manual from templates and references its own SDK in that step.
SELECTION = {
    "NeuralChroma": [
        "guides/mac-manual.md", "guides/lessons.json",
        "website", "authors.xml", "po/*.po", "modernization/packaging/THIRD_PARTY_NOTICES.md",
        "modernization/desktop/pnpm-lock.yaml", "modernization/desktop/src-tauri/Cargo.lock",
    ],
    "Neural-Vektor": [
        "guides/mac-manual.md", "guides/lessons.json",
        "website", "AUTHORS", "TRANSLATORS", "NOTICE.md", "studio/release/mac-deps.json",
        "studio/desktop/package-lock.json", "studio/engine/package-lock.json",
        "studio/release/site/package-lock.json", "studio/vectorize/Cargo.lock",
        "studio/desktop/src-tauri/Cargo.lock",
    ],
    "Audacity-Studio": [
        "guides/mac-manual.md", "guides/lessons.json",
        "website", "LICENSE.txt", "au3/src/AboutDialog.cpp", "au3/locale/*.po", "desktop/stems/models.json",
        "desktop/package-lock.json", "desktop/src-tauri/Cargo.lock", "desktop/stems/requirements.txt",
        "swiftui/app/Package.resolved",
    ],
    "OVP-Studio": [],
}


def run(*args, cwd, **options):
    subprocess.run(args, cwd=cwd, check=True, **options)


def checkout(destination, repo, rev, local):
    """Resolve a full SHA in a clean, disposable checkout without tokens or tags."""
    remote = str(local.resolve() / repo) if local else "https://github.com/TheMarco/" + repo + ".git"
    run("git", "init", "-q", cwd=destination)
    run("git", "remote", "add", "origin", remote, cwd=destination)
    files = SELECTION[repo]
    if files:
        patterns = "".join("/" + f + "\n" for f in files)
        run("git", "sparse-checkout", "set", "--no-cone", "--stdin", cwd=destination, input=patterns, text=True)
    options = ["--filter=blob:none"] if files and not local else []
    run("git", "fetch", "--quiet", "--no-tags", "--depth=1", *options, "origin", rev, cwd=destination)
    run("git", "checkout", "--quiet", "--detach", rev, cwd=destination)
    actual = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=destination, text=True).strip()
    if actual != rev:
        raise RuntimeError("Unexpected source revision for " + repo)
    if repo == "OVP-Studio":
        run(sys.executable, "website/build.py", cwd=destination)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--local", type=Path, help="Use existing editor repositories, named as on GitHub")
    args = parser.parse_args()
    revisions = json.loads((HERE / "sources.json").read_text())
    if set(revisions) != set(SELECTION):
        raise ValueError("Unexpected editor list")
    BASE.mkdir(parents=True, exist_ok=True)
    for repo, rev in revisions.items():
        if not re.fullmatch(r"[a-f0-9]{40}", rev):
            raise ValueError("Use a full Git commit for " + repo)
        final = BASE / repo
        if final.exists():
            head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True, cwd=final).strip()
            dirty = subprocess.check_output(["git", "status", "--porcelain"], text=True, cwd=final)
            if head != rev or dirty:
                raise RuntimeError(f"Use an empty SUITE_INPUTS directory instead of replacing {final}")
            if repo == "OVP-Studio":
                run(sys.executable, "website/build.py", cwd=final)
            continue
        with tempfile.TemporaryDirectory(dir=BASE) as temporary:
            path = Path(temporary) / repo
            path.mkdir()
            checkout(path, repo, rev, args.local)
            path.rename(final)
        print("Prepared", repo, rev[:12], flush=True)


if __name__ == "__main__":
    main()
