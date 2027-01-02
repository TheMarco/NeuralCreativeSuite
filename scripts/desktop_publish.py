"""Turn reviewed GitHub Actions artifacts into two release candidates on the signing Mac.

No publication or installation. Only the ZIPs with digests in desktop-sources.json
are accepted. Never pass an editor checkout or an integration kit to this tool.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile

sys.dont_write_bytecode = True
import desktop_release as native
import help_runtime
import media_notices

ROOT = native.ROOT
TOOLS = ROOT / "scripts"
PROJECTS = {"hub": "NeuralCreativeSuite", "ovp": "OVP-Studio", "vektor": "Neural-Vektor",
            "chroma": "NeuralChroma", "audacity": "Audacity-Studio"}
PLATFORMS = {"windows": ("Windows", ".exe", ".zip"), "linux": ("Linux", "", ".tar.gz")}
RELEASE = "0.2.5"
OPENSSL = shutil.which("openssl")


def preflight():
    if not OPENSSL or not re.match(r"OpenSSL (?:[3-9]|[1-9][0-9]+)\.",
                                   subprocess.check_output([OPENSSL, "version"], text=True)):
        raise ValueError("Use OpenSSL 3 or newer on PATH to verify all release signatures")


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def make_signer(work):
    path = work / "DesktopSigner"
    subprocess.run(["swiftc", "-parse-as-library", "-O", "-DSUITE_DISTRIBUTION", "-DSUITE_DESKTOP_PUBLISHER",
                    TOOLS / "ReleaseSigner.swift", TOOLS / "DesktopSigner.swift",
                    ROOT / "apps/installer/Package.swift", "-o", path], check=True)
    mac = runpy.run_path(str(TOOLS / "mac-release.py"))
    mac["sign"].__globals__["SIGNING"] = mac["identity"]()
    mac["sign"](path, "--identifier", "studio.neural.release-signer")
    if subprocess.check_output([path, "public-key"], text=True).strip() != native.public_key():
        raise ValueError("Desktop key does not match the installed clients")
    return path


def unpack(tar, payload, role):
    size = 0
    seen = set()
    for f in tar:
        parts = f.name.split("/")
        if (not f.isfile() or f.sparse is not None or len(f.name) > 512 or f.name.lower() in seen
                or len(seen) >= 16384 or any(not re.fullmatch(r"[A-Za-z0-9 ._@+()-]{1,220}", p)
                or p.endswith((".", " ")) or p.lower() in {".ssh", ".git", ".env"}
                or re.fullmatch(r"aux|nul|con|prn|com[1-9]|lpt[1-9]", p.split(".")[0], re.I) for p in parts)):
            raise ValueError(f"Unsafe {role} payload entry: {f.name!r}")
        size += f.size
        if f.size < 0 or size > 6_000_000_000:
            raise ValueError("Unexpected expanded package size")
        path = payload.joinpath(*parts)
        path.parent.mkdir(parents=True, exist_ok=True)
        with tar.extractfile(f) as src, path.open("xb") as dst:
            shutil.copyfileobj(src, dst, length=1024 * 1024)
        if path.stat().st_size != f.size or native.blocked_file(role, f.name, path):
            raise ValueError(f"Blocked {role} file: {f.name!r}")
        path.chmod(0o755 if f.mode & 0o111 else 0o644)
        seen.add(f.name.lower())
    return seen


def stage(inputs, role, os, pin, package):
    label, suffix, _ = PLATFORMS[os]
    record = pin["artifacts"][os]
    archive = inputs / str(pin["run"]) / f"{role}-{label}.zip"
    if (not re.fullmatch("[0-9a-f]{40}", pin["commit"]) or not re.fullmatch("[0-9a-f]{40}", pin["sdk"])
            or not isinstance(pin["run"], int) or pin["run"] <= 0
            or "sha256:" + digest(archive) != record["digest"]):
        raise ValueError(f"Check the pinned {os} CI artifact for {role}")
    payload = package / "payload"
    payload.mkdir(parents=True)
    base = f"{role}-{os}"
    with zipfile.ZipFile(archive) as z:
        if (sorted(z.namelist()) != [base + ".json", base + ".tar.gz"]
                or z.getinfo(base + ".json").file_size > 4096 or z.getinfo(base + ".tar.gz").file_size > 1_900_000_000):
            raise ValueError("Unexpected CI envelope")
        info = json.loads(z.read(base + ".json"))
        with z.open(base + ".tar.gz") as stream, tarfile.open(fileobj=stream, mode="r|gz") as tar:
            files = unpack(tar, payload, role)
    if info != dict(arch="x86_64", os=os, channel="stable", role=role, publicKey=native.public_key(),
                    version=pin["version"], source=pin["commit"], suite=pin["sdk"], files=len(files)):
        raise ValueError(f"Unexpected {role} provenance for {os}")
    if role == "hub":
        help_runtime.check_source_notices()
        for name in help_runtime.FILES:
            if (payload / "licenses/help" / name).read_bytes() != (help_runtime.NOTICES / name).read_bytes():
                raise ValueError(f"Help notice mismatch for {name}")
        native.require_pin(payload / ("neural-hubd" + suffix))
    elif os == "linux" and "ubuntu-dependencies.txt" not in files:
        raise ValueError(f"Missing Ubuntu dependency list for {role}")
    if role == "chroma":
        notices = payload / ("" if os == "windows" else "lib/NeuralChroma") / "worker/Notices"
        required = ["COPYING", "LICENSE", "AUTHORS", "LGPL-3.0.txt", "THIRD_PARTY_NOTICES.md", "Sources.txt"]
        required += (["MSYS2-licenses.tar.gz", "BuildPackages.txt", "runtime-packages.txt"]
                     if os == "windows" else ["Ubuntu/GPL-3", "Ubuntu/LGPL-3"])
        if any(not (notices / file).stat().st_size for file in required):
            raise ValueError("Missing image worker notices")
        if (notices / "Sources.txt").read_text().splitlines()[0] != (
                "https://github.com/TheMarco/NeuralChroma/tree/" + pin["commit"]):
            raise ValueError("Image worker notices belong to another revision")
        # Some MSYS2 builds omit GEGL's own license directory. Preserve
        # upstream notices and contributor lists for these two exact versions.
        sources = (notices / "Sources.txt").read_text()
        for name, version in (("gegl", "0.4.72"), ("babl", "0.1.128")):
            match = f"mingw-w64-ucrt-x86_64-{name} {version}-" if os == "windows" else f"/{name}-{version}.tar.xz"
            if match not in sources:
                raise ValueError(f"Review {name} attribution for the new engine version")
        credit = ROOT / "licenses/desktop/chroma/GEGL-babl.txt"
        if credit.is_symlink() or not credit.is_file() or not credit.stat().st_size:
            raise ValueError("Invalid image engine notice")
        with (notices / credit.name).open("xb") as target:
            target.write(credit.read_bytes())
    if role == "audacity":
        credits = ROOT / "licenses/desktop/audacity"
        names = {"README.md", "Engine.txt", "Audacity.txt", "ICU.txt", "Sources.json", "QtCore.txt",
                 "Apache-2.0.txt", "GPL-3.0-only.txt", "LGPL-3.0-only.txt", "Qt-GPL-exception-1.0.txt"}
        if {p.name for p in credits.iterdir()} != names:
            raise ValueError("Unexpected audio engine notices")
        (payload / "Notices").mkdir()
        for name in sorted(names):
            src = credits / name
            if src.is_symlink() or not src.is_file() or not src.stat().st_size:
                raise ValueError("Invalid audio engine notice")
            shutil.copyfile(src, payload / "Notices" / name)
        bundle = native.CERTIFI_PATH if os == "windows" else "lib/Audacity Studio/" + native.CERTIFI_PATH
        if not (payload / bundle).is_file():
            raise ValueError("Missing the audio worker CA bundle")
    exe = native.BIN[role] + suffix
    native.require_pin((payload if exe.lower() in files else payload / "bin") / exe)
    print(f"Verified {os} {role} {info['version']} with {len(files)} files", flush=True)
    return {"version": info["version"], "build": pin["build"]}


def check_signature(key, msg, sig):
    with tempfile.TemporaryDirectory(dir=key.parent) as tmp:
        path = Path(tmp) / "input"
        raw = Path(tmp) / "signature"
        path.write_bytes(msg)
        raw.write_bytes(sig)
        subprocess.run([OPENSSL, "pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER",
                        "-inkey", key, "-in", path, "-sigfile", raw], check=True, stdout=subprocess.DEVNULL)


def verify(out, os, pins):
    key = out / "public.der"
    key.write_bytes(bytes.fromhex("302a300506032b6570032100" + native.public_key()))
    packages = out / "Installer/Packages"
    if {p.name for p in packages.iterdir()} != set(PROJECTS):
        raise ValueError("Unexpected packages")
    suffix = PLATFORMS[os][1]
    if digest(out / "Installer" / ("Install Neural Hub" + suffix)) != digest(
            packages / "hub/payload" / ("neural-manager" + suffix)):
        raise ValueError("Unexpected installer")
    versions = {}
    for role, pin in pins.items():
        folder = packages / role
        body = (folder / "manifest.json").read_bytes()
        check_signature(key, body, (folder / "manifest.sig").read_bytes())
        payload = folder / "payload"
        files = {p.relative_to(payload).as_posix(): digest(p) for p in payload.rglob("*") if p.is_file()}
        versions[role] = {"version": pin["version"], "build": pin["build"]}
        if json.loads(body) != dict(format="neural-desktop-v1", os=os, arch="x86_64", channel="stable",
                                    package=role, version=f"{pin['version']}+build.{pin['build']}", files=files):
            raise ValueError("Unexpected signed package")
    record = json.loads((out / "notice.json").read_bytes())
    check_signature(key, record["manifest"].encode(), bytes.fromhex(record["signature"]))
    if json.loads(record["manifest"]) != dict(format="neural-desktop-updates-v1", channel="stable",
                                             os=os, arch="x86_64", packages=versions):
        raise ValueError("Unexpected release notice")
    return record


def archive_kit(out, os, destination, pins):
    label, _, ext = PLATFORMS[os]
    kit = out / "Installer"
    name = f"Neural-Creative-Suite-{RELEASE}-{label}-x64"
    dest = destination / (name + ext)
    sources = ["# Corresponding source", "", "These are the exact source revisions for this release.", ""]
    for role, pin in pins.items():
        project = PROJECTS[role]
        sources.append(f"- [{project} {pin['version']}](https://github.com/TheMarco/{project}/tree/{pin['commit']})")
    sources += ["", "The signed Hub and editor packages contain their respective notices. The local help runtime",
                "source is in Source alongside this file. The optional language model is a separate download."]
    (kit / "Sources.md").write_text("\n".join(sources) + "\n")
    (kit / "Source").mkdir()
    shutil.copy2(help_runtime.archive(), kit / "Source")
    # Keep the complete helper buildable without a Git checkout or a network
    # connection. CMake reads ../../licenses/help/runtime.json from its source.
    for rel in ["tools/help-runtime/main.cpp", "tools/help-runtime/CMakeLists.txt",
                *("licenses/help/" + name for name in help_runtime.FILES)]:
        dest_file = kit / "Source" / rel
        dest_file.parent.mkdir(parents=True, exist_ok=True)
        # Read the Hub input commit, even if the publisher has moved forward.
        data = subprocess.check_output(["git", "show", f"{pins['hub']['commit']}:{rel}"], cwd=ROOT)
        if data != (ROOT / rel).read_bytes():
            raise ValueError(f"Release helper differs from the Hub input: {rel}")
        dest_file.write_bytes(data)
    media_notices.include(kit / "Source")
    shutil.copy2(TOOLS / "desktop-sources.json", kit / "Source")
    shutil.copy2(ROOT / "docs/Desktop installation.md", kit / "Read Me.md")
    shutil.copy2(kit / "Packages/hub/payload/Using Neural Hub.md", kit)
    if os == "windows":
        with zipfile.ZipFile(dest, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as z:
            for p in sorted(kit.rglob("*")):
                if p.is_file():
                    z.write(p, (Path("Installer") / p.relative_to(kit)).as_posix())
    else:
        with tarfile.open(dest, "x:gz", format=tarfile.GNU_FORMAT, compresslevel=6) as t:
            for p in sorted(kit.rglob("*")):
                if p.is_file():
                    info = t.gettarinfo(str(p), (Path("Installer") / p.relative_to(kit)).as_posix())
                    info.uname = info.gname = ""
                    info.uid = info.gid = 0
                    with p.open("rb") as f:
                        t.addfile(info, f)
    if not 1_000_000 < dest.stat().st_size < 2_000_000_000:
        raise ValueError("Unexpected final archive size")
    print("Ready for native tests:", dest.name, dest.stat().st_size, flush=True)
    return dest


def publish(inputs, work):
    preflight()
    readme = (ROOT / "docs/Desktop installation.md").read_text()
    runtime = readme.split("sudo apt install ", 1)[1].split("`" * 3, 1)[0].replace(chr(92), "").split()
    if runtime != (TOOLS / "ubuntu-runtime.txt").read_text().split():
        raise ValueError("The guide and native Ubuntu dependency check disagree")
    pins = json.loads((TOOLS / "desktop-sources.json").read_bytes())
    if set(pins) != set(PROJECTS) or pins["hub"]["sdk"] != pins["hub"]["commit"]:
        raise ValueError("Expected exact release pins for Hub and all editors")
    work.mkdir(parents=True, mode=0o700)
    for os, (_, suffix, _) in PLATFORMS.items():
        out = work / os
        packages = out / "Installer/Packages"
        versions = {role: stage(inputs, role, os, pin, packages / role) for role, pin in pins.items()}
        (out / "versions.json").write_text(json.dumps(versions))
        shutil.copy2(packages / "hub/payload" / ("neural-manager" + suffix),
                     out / "Installer" / ("Install Neural Hub" + suffix))
    signer = make_signer(work)
    archives = work / "Archives"
    archives.mkdir()
    notices = []
    sums = []
    for os in PLATFORMS:
        out = work / os
        subprocess.run([signer, "desktop", os, out], check=True)
        notices.append(verify(out, os, pins))
        dest = archive_kit(out, os, archives, pins)
        sums.append(f"{digest(dest)}  {dest.name}\n")
    (archives / "SHA256SUMS").write_text("".join(sums))
    (work / "desktop-updates.json").write_text(json.dumps({"format": 1, "releases": notices}, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("work", type=Path)
    args = parser.parse_args()
    publish(args.inputs.resolve(strict=True), args.work.resolve())
