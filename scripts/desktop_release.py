"""Build release payloads. CI sees a public verification key only.

The integration kits in desktop_kit.py deliberately have no distribution mode.
This script makes *unsigned* payload archives with no installer. On the signing
Mac, verify the build's source revision and inspect those exact files before
signing. The Mac publisher constructs the installer and the signed release index.
"""
import argparse
import json
import mmap
from hashlib import file_digest, sha256
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib

sys.dont_write_bytecode = True
import help_runtime

ROOT = Path(__file__).resolve().parents[1]
WINDOWS = os.name == "nt"
OS = "windows" if WINDOWS else "linux"
SUFFIX = ".exe" if WINDOWS else ""
BIN = {"hub": "neural-manager", "ovp": "ovp-desktop", "chroma": "gimp-next-desktop",
       "vektor": "neuralvektor", "audacity": "audacity-studio-desktop"}
CONFIG = {"ovp": "apps/desktop", "chroma": "modernization/desktop",
          "vektor": "studio/desktop", "audacity": "desktop"}


def public_key():
    keys = re.findall(r'static let publicKey = "([a-f0-9]{64})"', (ROOT / "apps/installer/Package.swift").read_text())
    if len(keys) != 1:
        raise ValueError("Expected a single pinned verification key")
    return keys[0]


def revision(folder):
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=folder, text=True).strip()


def require_pin(file):
    """Check actual linked bytes as well as the build inputs. Native enrollment
    tests are still required before publishing any signed kit."""
    with file.open("rb") as src, mmap.mmap(src.fileno(), 0, access=mmap.ACCESS_READ) as data:
        if data.find(public_key().encode("ascii")) < 0:
            raise ValueError(f"Missing the release verification key in {file.name}")


def sdk_record(sdk):
    lib = "hub_client.lib" if WINDOWS and b"windows-gnu" not in (sdk / "rustc.txt").read_bytes() else "libhub_client.a"
    require_pin(sdk / lib)
    hashes = {}
    for name in [lib, "bridge.rs", "rustc.txt"]:
        with (sdk / name).open("rb") as src:
            hashes[name] = file_digest(src, "sha256").hexdigest()
    return dict(channel="stable", os=OS, arch="x86_64", suite=revision(ROOT), publicKey=public_key(), hashes=hashes)


def check_sdk(out, role):
    sdk = (out / "SDK").resolve(strict=True)
    if os.getenv("HUB_DESKTOP_TESTING") or (role != "hub" and Path(os.environ["NEURAL_HUB_SDK"]).resolve() != sdk):
        raise ValueError("An editor must use this distribution's stable SDK")
    record = json.loads((sdk / "stable.json").read_bytes())
    if record != sdk_record(sdk):
        raise ValueError("Unexpected release SDK, revision, public key or channel")
    return record


def build(out, hub):
    """Build the stable broker and manager or only the editor SDK."""
    env = dict(os.environ, HUB_RELEASE_KEY=public_key())
    if os.getenv("HUB_DESKTOP_TESTING") or os.getenv("HUB_APPLE_TEAM") or os.getenv("CARGO_BUILD_TARGET"):
        raise ValueError("Use a clean native build with no test or cross-compile settings")
    compiler = subprocess.check_output(["rustc", "-vV"], cwd=ROOT)
    gnu = WINDOWS and b"host: x86_64-pc-windows-gnu" in compiler
    if gnu and hub:
        raise ValueError("The Windows manager requires MSVC")
    packages = ["-p", "hub-client"]
    if hub:
        packages.extend(["-p", "neural-hubd", "-p", "neural-manager", "--features", "tauri/custom-protocol"])
    out.mkdir(parents=True, exist_ok=False)
    env["CARGO_TARGET_DIR"] = str(out / "target")
    subprocess.run(["cargo", "build", "--release", "--locked", *packages], env=env, cwd=ROOT, check=True)
    release = out / "target/release"
    sdk = out / "SDK"
    sdk.mkdir()
    lib = "hub_client.lib" if WINDOWS and not gnu else "libhub_client.a"
    for src in (ROOT / "bindings/bridge.rs", *ROOT.glob("bindings/include/*"),
                ROOT / "docs/Windows and Linux.md", release / lib):
        shutil.copy2(src, sdk)
    (sdk / "rustc.txt").write_bytes(compiler)
    (sdk / "stable.json").write_text(json.dumps(sdk_record(sdk), sort_keys=True) + "\n")
    if hub:
        payload = out / "payload"
        payload.mkdir()
        for name in ("neural-manager", "neural-hubd"):
            shutil.copy2(release / (name + SUFFIX), payload)
        shutil.copy2(ROOT / "apps/manager/icons/hub.png", payload / "NeuralHub.png")
        shutil.copy2(ROOT / "catalog/LICENSE-lucide", payload / "LICENSE-lucide")
        shutil.copy2(ROOT / "docs/Windows and Linux.md", payload / "Using Neural Hub.md")
        help_runtime.install(payload, payload)
        stage(out, "hub", payload, ROOT)
    else:
        # Keep enough space on the runner for the full editor and its native workers.
        shutil.rmtree(out / "target")
        print("Native release SDK prepared in", sdk)


# The audio worker uses certifi for model downloads. Pin its public CA
# bundle by contents and path without allowing any other PEM file.
CERTIFI_PATH = "engine/stems/_internal/certifi/cacert.pem"
CERTIFI_SHA256 = "bb92c6ac31c92f4f553bffd6bf093db02c858c23e111b0b4df9bafa3fdbe00d1"


def blocked_file(role, path, file):
    if role == "audacity" and path in {CERTIFI_PATH, "lib/Audacity Studio/" + CERTIFI_PATH}:
        return file.stat().st_size != 223646 or sha256(file.read_bytes()).hexdigest() != CERTIFI_SHA256
    return file.suffix.lower() in {".pem", ".pfx", ".p12", ".key", ".gguf"}


def stage(out, role, src, editor):
    if role == "hub":
        version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    else:
        config = editor / CONFIG[role] / "src-tauri/tauri.conf.json"
        version = json.loads(config.read_bytes())["version"]
    exe = BIN[role] + SUFFIX
    if not (src / exe).is_file() and (WINDOWS or not (src / "bin" / exe).is_file()):
        raise ValueError(f"Missing {role} executable at {src}")
    record = check_sdk(out, role)
    require_pin(src / exe if (src / exe).exists() else src / "bin" / exe)
    if role == "hub":
        require_pin(src / ("neural-hubd" + SUFFIX))
    dest = out / "candidate"
    dest.mkdir(exist_ok=False, parents=True)
    paths = sorted(src.rglob("*"))
    if not paths or len(paths) > 32_768:
        raise ValueError("Unexpected release payload size")
    seen = set()
    with tarfile.open(dest / f"{role}-{OS}.tar.gz", mode="x:gz", compresslevel=5, dereference=True) as tar:
        for file in paths:
            rel = file.relative_to(src).as_posix()
            if file.is_symlink():
                target = file.resolve(strict=True)
                if not target.is_relative_to(src) or not target.is_file():
                    raise ValueError(f"Invalid link in native package: {rel}")
            if file.is_dir():
                continue
            if (not file.is_file() or rel.casefold() in seen
                    or blocked_file(role, rel, file)
                    or any(p in {".git", ".env", ".ssh"} for p in file.relative_to(src).parts)):
                raise ValueError(f"Invalid release file: {rel}")
            seen.add(rel.casefold())
            tar.add(file, arcname=rel, recursive=False)
    ca = CERTIFI_PATH if WINDOWS else "lib/Audacity Studio/" + CERTIFI_PATH
    if role == "audacity" and ca.casefold() not in seen:
        raise ValueError("The audio worker requires its certificate bundle")
    stamp = dict(os=OS, arch="x86_64", role=role, version=version, suite=revision(ROOT),
                 source=revision(editor), publicKey=record["publicKey"], channel=record["channel"], files=len(seen))
    (dest / f"{role}-{OS}.json").write_text(json.dumps(stamp, sort_keys=True) + "\n")
    print("Staged unsigned inputs:", stamp)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["sdk", "hub", *CONFIG])
    parser.add_argument("work", type=Path)
    parser.add_argument("--payload", type=Path)
    parser.add_argument("--editor", type=Path, default=Path.cwd())
    args = parser.parse_args()
    if platform.system() not in {"Windows", "Linux"} or platform.machine().lower() not in {"x86_64", "amd64"}:
        parser.error("These builds require native x64 Windows or Linux")
    if args.command in ("hub", "sdk"):
        build(args.work.resolve(), args.command == "hub")
    elif not args.payload:
        parser.error("Specify the full installed editor directory")
    else:
        stage(args.work.resolve(), args.command, args.payload.resolve(strict=True), args.editor.resolve(strict=True))
