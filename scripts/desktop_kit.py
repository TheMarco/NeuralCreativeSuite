"""Produce an isolated Windows/Linux Hub integration kit, never a public release.

Keep the build directory private. Only Installer/ and SDK/ are distributable
between test machines of the same OS and CPU. The test signing key never leaves
the build machine. There is no production-key or publication mode here.
"""
import argparse
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess as sp
import sys
import tempfile
import tomllib

sys.dont_write_bytecode = True
import help_runtime

ROOT = Path(__file__).resolve().parents[1]
WIN = os.name == "nt"
SUFFIX = ".exe" if WIN else ""
LIB = "hub_client.lib" if WIN else "libhub_client.a"
BINS = {"audacity": "audacity-studio-desktop", "chroma": "gimp-next-desktop",
        "ovp": "ovp-desktop", "vektor": "neuralvektor"}
SETUP = "Install Neural Hub" + SUFFIX
ARCH = {"amd64": "x86_64", "arm64": "aarch64"}.get(platform.machine().lower(), platform.machine().lower())


def invoke(args, **kw):
    sp.run(args, cwd=ROOT, check=True, **kw)


def digest(path):
    with path.open("rb") as stream:
        return file_digest(stream, "sha256").hexdigest()


def public(key):
    data = sp.check_output(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"])
    if len(data) != 44 or data[:12].hex() != "302a300506032b6570032100":
        raise ValueError("An Ed25519 test key is required.")
    return data[12:].hex()


def sign(output, role, version, key, build_number=1):
    payload = output / "payload"
    if not 0 < build_number < 2**32:
        raise ValueError("Set a positive 32-bit build number")
    if not re.fullmatch(r"[A-Za-z0-9.+-]{1,64}", version):
        raise ValueError(f"Unsupported package version {version!r}")
    files = {}
    seen = set()
    for p in sorted(payload.rglob("*")):
        relative = p.relative_to(payload).as_posix()
        if p.is_symlink() or p.suffix.lower() in {".pem", ".pfx", ".gguf", ".key"}:
            raise ValueError(f"Refusing to package {relative}")
        if p.is_file():
            for part in relative.split("/"):
                if (not re.fullmatch(r"[A-Za-z0-9 ._@+()-]{1,220}", part)
                        or part.endswith((" ", "."))
                        or re.fullmatch(r"AUX|NUL|CON|PRN|COM[1-9]|LPT[1-9]", part.split(".")[0], re.I)):
                    raise ValueError(f"Unsupported package path {relative!r}")
            if len(relative) > 512 or relative.lower() in seen:
                raise ValueError(f"Long or duplicate package path {relative!r}")
            seen.add(relative.lower())
            files[relative] = digest(p)
    if not 1 <= len(files) <= 16_384:
        raise ValueError(f"Unexpected file count for {role}: {len(files)}")
    if re.fullmatch(r"[0-9]{1,9}(\.[0-9]{1,9}){0,3}", version):
        version += f"+build.{build_number}"
    data = dict(format="neural-desktop-v1", package=role, os="windows" if WIN else "linux", arch=ARCH,
                channel="testing", version=version, files=files)
    manifest = output / "manifest.json"
    manifest.write_bytes(json.dumps(data, sort_keys=True, separators=(",", ":")).encode())
    if manifest.stat().st_size > 8 << 20:
        raise ValueError(f"Oversized manifest for {role}")
    invoke(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key, "-in", manifest,
            "-out", output / "manifest.sig"])


def write_notice(work):
    """Build a small signed test record alongside the installer. Never publish it."""
    key = work / "desktop.pem"
    versions = {}
    for package in sorted((work / "Installer/Packages").iterdir()):
        if package.name not in ("hub", *BINS):
            continue
        path = package / "manifest.json"
        invoke(["openssl", "pkeyutl", "-verify", "-rawin", "-inkey", key,
                "-in", path, "-sigfile", package / "manifest.sig"], stdout=sp.DEVNULL)
        m = json.loads(path.read_bytes())
        if (m["package"] != package.name or m["channel"] != "testing" or m["arch"] != ARCH
                or m["os"] != ("windows" if WIN else "linux") or m["format"] != "neural-desktop-v1"):
            raise ValueError("This package belongs to another kit")
        version, _, number = m["version"].partition("+build.")
        if re.fullmatch(r"[0-9]{1,9}(\.[0-9]{1,9}){0,3}", version):
            versions[m["package"]] = {"version":version, "build":int(number or 0)}
    notice = dict(format="neural-desktop-updates-v1", os="windows" if WIN else "linux",
                  arch=ARCH, channel="testing", packages=versions)
    record = json.dumps(notice, sort_keys=True, separators=(",", ":"))
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        message = Path(tmp) / "notice"
        message.write_bytes(record.encode())
        signature = sp.check_output(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", key,
                                     "-in", message]).hex()
    feed = {"format":1, "releases":[{"manifest": record, "signature":signature}]}
    dest = work / "desktop-updates.json"
    dest.write_text(json.dumps(feed, indent=2) + "\n", encoding="utf-8")
    return dest


def build(work, sdk_only=False, build_number=1):
    work.mkdir(exist_ok=True, parents=True)
    key = work / "desktop.pem"
    if not key.exists():
        invoke(["openssl", "genpkey", "-algorithm", "Ed25519", "-out", key])
        key.chmod(0o600)
    env = dict(os.environ, HUB_DESKTOP_TESTING="1", HUB_RELEASE_KEY=public(key))
    packages = ["-p", "hub-client"]
    if not sdk_only:
        packages += ["-p", "neural-manager", "-p", "neural-hubd"]
    invoke(["cargo", "build", "--release", "--locked", *packages], env=env)
    built = Path(env.get("CARGO_TARGET_DIR", ROOT / "target")) / "release"
    sdk = work / "SDK"
    sdk.mkdir(exist_ok=True)
    for src in (ROOT / "bindings/bridge.rs", *ROOT.glob("bindings/include/*"),
                ROOT / "docs/NeuralHubHelp.html", built / LIB):
        shutil.copy2(src, sdk)
    (sdk / "test-public-key.txt").write_text(public(key) + "\n")
    compiler = sp.check_output(["rustc", "-vV"], cwd=ROOT)
    (sdk / "rustc.txt").write_bytes(compiler)
    print(f"NEURAL_HUB_SDK={sdk}", flush=True)
    if sdk_only:
        return
    dest = work / "Installer"
    if dest.exists():
        raise ValueError("Use a new build directory or move its Installer folder first.")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        kit = Path(tmp) / "Installer"
        package = kit / "Packages/hub"
        payload = package / "payload"
        payload.mkdir(parents=True)
        for name in ("neural-manager", "neural-hubd"):
            shutil.copy2(built / (name + SUFFIX), payload)
        shutil.copy2(payload / ("neural-manager" + SUFFIX), kit / SETUP)
        shutil.copy2(ROOT / "apps/manager/icons/hub.png", payload / "NeuralHub.png")
        shutil.copy2(ROOT / "catalog/LICENSE-lucide", payload / "LICENSE-lucide")
        help_runtime.install(payload, payload)
        sign(package, "hub", version, key, build_number)
        shutil.copy2(ROOT / "docs/Desktop testing.md", kit / "Read me.md")
        kit.replace(dest)
    write_notice(work)
    print(f"Installer is ready in {dest}", flush=True)


def add_editor(work, role, version, src, build_number=1):
    name = BINS[role] + SUFFIX
    flat, nested = (src / name).is_file(), (src / "bin" / name).is_file()
    if flat == nested or (WIN and nested):
        raise ValueError(f"Expected one {name} at the package root or, on Linux, in bin/")
    if src == work or src in work.parents or work in src.parents and not src.is_relative_to(work / "staged"):
        raise ValueError("Use a dedicated editor payload outside the kit, or in staged/<editor>.")
    package = work / "Installer/Packages" / role
    if not package.parent.is_dir():
        raise ValueError("Build the Hub kit first.")
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        out = Path(tmp) / "editor"
        shutil.copytree(src, out / "payload", symlinks=True)
        sign(out, role, version, work / "desktop.pem", build_number)
        out.rename(package)
    write_notice(work)


def installed_root(work):
    if WIN:
        root = Path(os.environ["LOCALAPPDATA"])
    else:
        root = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share"))
    return root / ("NeuralHub-testing-" + sha256(public(work/"desktop.pem").encode()).hexdigest()[:16])


def binary(root, role="hub"):
    data = json.loads((root / "desktop.json").read_bytes())[role]
    manifest = data["manifest"].encode()
    name = "neural-manager" if role == "hub" else BINS[role]
    folder = root / "packages" / (role + "-" + sha256(manifest).hexdigest()[:24])
    files = json.loads(manifest)["files"]
    relative = name + SUFFIX
    if not WIN and role != "hub" and f"bin/{relative}" in files:
        relative = f"bin/{relative}"
    exe = folder / relative
    if digest(exe) != files[relative]:
        raise ValueError(f"Hash mismatch for {role}")
    return exe


def check(work):
    installer = work / "Installer" / SETUP
    root = installed_root(work)
    engine = installer.parent / "Packages/hub/payload" / ("neural-hubd" + SUFFIX)
    help_runtime.verify(engine.parent, engine.parent)
    for _ in range(2):
        invoke([installer, "--test-install"], timeout=120)
    before = (root / "desktop.json").read_bytes()
    # Invalid signature must fail even when this kit was already installed.
    signature = installer.parent / "Packages/hub/manifest.sig"
    initial = signature.read_bytes()
    try:
        signature.write_bytes(bytes(64))
        failed = sp.run([installer, "--test-install"], timeout=30)
        if failed.returncode != 1 or (root / "desktop.json").read_bytes() != before:
            raise ValueError("An invalid receipt changed the installation")
    finally:
        signature.write_bytes(initial)
    app = binary(root)
    print("Verified setup, reinstall and bad-signature rejection.", flush=True)
    # Exercise the actual installed manager with both a newer signed kit and
    # a signed site response, without installing either or contacting the site.
    package = signature.parent
    manifest = package / "manifest.json"
    original = manifest.read_bytes()
    current = json.loads(original)
    invoke([app, "--test-updates-none", write_notice(work)], timeout=30)
    try:
        version, _, number = current["version"].partition("+build.")
        sign(package, "hub", version, work / "desktop.pem", int(number or 0) + 1)
        invoke([app, "--test-updates-new", write_notice(work)], timeout=30)
        if (root / "desktop.json").read_bytes() != before:
            raise ValueError("Checking for updates changed the installed apps")
    finally:
        manifest.write_bytes(original)
        signature.write_bytes(initial)
        write_notice(work)
    invoke([app, "--test-updates-none", work / "desktop-updates.json"], timeout=30)
    print("Verified local and online update detection, including a build-only change.", flush=True)
    invoke([app, "--test-connection"], timeout=45)
    print("The installed manager authenticated the broker and read Local AI status.", flush=True)
    # Swap a new signed Hub identity into the same test profile while the
    # original daemon still owns the endpoint. No running editor is disrupted.
    with tempfile.TemporaryDirectory(dir=work) as temp:
        newkit = Path(temp) / "update"
        shutil.copytree(installer.parent, newkit)
        package = newkit / "Packages/hub"
        (package / "payload/build.txt").write_text("Integration check")
        sign(package, "hub", "0.2.0+test", work / "desktop.pem")
        invoke([newkit / SETUP, "--test-install"], timeout=120)
        replacement = binary(root)
        if app == replacement:
            raise ValueError("Hub update did not activate")
        invoke([replacement, "--test-connection"], timeout=45)
    invoke([installer, "--test-install"], timeout=120)
    invoke([app, "--test-connection"], timeout=45)
    print("Verified live broker replacement and return to the original kit.", flush=True)
    print(f"Manager: {app}")


if __name__ == "__main__":
    if sys.platform not in ("win32", "linux"):
        sys.exit("Run on Windows or Linux.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("build", "sdk", "add", "check", "locate"))
    parser.add_argument("work", type=Path)
    parser.add_argument("--editor", choices=BINS)
    parser.add_argument("--payload", type=Path)
    parser.add_argument("--version")
    parser.add_argument("--build-number", type=int, default=1)
    args = parser.parse_args()
    directory = args.work.resolve()
    if args.operation in ("build", "sdk"):
        build(directory, args.operation == "sdk", args.build_number)
    elif args.operation == "add":
        if not (args.payload and args.version and args.editor):
            parser.error("add requires --editor, --payload and --version")
        add_editor(directory, args.editor, args.version, args.payload.resolve(), args.build_number)
    elif args.operation == "locate":
        print(binary(installed_root(directory), args.editor or "hub"))
    else:
        check(directory)
