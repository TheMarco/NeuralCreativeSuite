#!/usr/bin/env python3
"""Build self-contained SwiftUI installers. Distribution requires stapled products and a release signer."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import help_runtime
import suite_guides
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PRODUCTS = {
    "hub": ("Neural Hub", "studio.neural.hub.development", "neural-manager"),
    "chroma": ("NeuralChroma Mac", "org.neuralchroma.studio.swiftui", "gimp-next-desktop"),
    "vektor": ("NeuralVektor", "com.aianddesign.neuralvektor", "NeuralVektor"),
    "audacity": ("Audacity Studio", "org.audacityteam.audacity-studio", "AudacityStudio"),
    "ovp": ("OVP Studio", "org.ovp.studio.macos", "OVPStudio"),
}
HELPERS = {
    "hub": ("MacOS/neural-hubd", "MacOS/neural-help-model"),
    "chroma": ("MacOS/gimp-next-worker",),
    "vektor": ("Resources/node", "Resources/nv-core.node", "Resources/nv-trace", "Resources/nv-vectorize"),
    "audacity": ("Helpers/StudioStemWorker", "Helpers/StudioAudioWorker.app/Contents/MacOS/StudioAudioWorker"),
    "ovp": ("MacOS/ovp", "MacOS/ovp-check", "MacOS/ovp-mcp", "MacOS/ffmpeg", "MacOS/ffprobe"),
}


def run(*args):
    subprocess.run(args, check=True)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def verify(app):
    run("/usr/bin/codesign", "--verify", "--deep", "--strict", app)


def archive(app, dest):
    run("/usr/bin/ditto", "-c", "-k", "--norsrc", "--noqtn", "--keepParent", app, dest)


def min_version(versions):
    return max(versions, key=lambda v: tuple(map(int, v.split("."))))


def native_files(contents):
    for folder, dirs, names in os.walk(contents):
        root = Path(folder)
        # Vektor calls only this entry point in the optional, independently
        # signed Inkscape app. Follow its load commands below. Other upstream
        # programs and Python extensions are outside Vektor's converter.
        if root == contents / "Resources/runtime/Inkscape.app":
            dirs.clear()
            yield root / "Contents/MacOS/inkscape"
            continue
        for name in names:
            path = root / name
            if path.is_symlink() or not path.is_file():
                continue
            if (path.suffix not in {".node", ".dylib", ".so"} and "Versions" not in path.parts
                    and not os.access(path, os.X_OK)):
                continue
            with path.open("rb") as stream:
                if stream.read(4) in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"):
                    yield path


def native_minimum(role, contents, declared):
    """Check the installed architecture, including helpers loaded after launch."""
    contents = contents.resolve()
    files = set(native_files(contents))
    for relative in ("MacOS/" + PRODUCTS[role][2], *HELPERS[role]):
        helper = contents / relative
        if helper not in files or (helper.suffix != ".node" and not os.access(helper, os.X_OK)):
            raise SystemExit(f"Missing or invalid {role} component: {relative}")

    def inspect(path):
        output = subprocess.check_output(
            ["/usr/bin/otool", "-arch", platform.machine(), "-hv", "-l", path], text=True)
        target = re.search(r"\bminos\s+([\d.]+)|\bcmd LC_VERSION_MIN_MACOSX\s+"
                           r"cmdsize \d+\s+version ([\d.]+)", output)
        if not target:
            raise SystemExit(f"Cannot determine the {platform.machine()} deployment target of {path}")
        loads = re.findall(r"\bcmd LC_(?:LOAD|LOAD_UPWARD|REEXPORT)_DYLIB\s+"
                           r"cmdsize \d+\s+name (.*?) \(offset \d+\)", output)
        bundle = next(parent for parent in path.parents if parent.name == "Contents")
        executable = path.parent if re.search(r"^MH_\S+ .*\bEXECUTE\b", output, re.M) else bundle / "MacOS"
        bases = {
            "@executable_path": (executable,),
            "@loader_path": (path.parent,),
            "@rpath": (bundle / "Frameworks", path.parent, bundle / "Resources/lib",
                       bundle / "Resources/lib/inkscape"),
        }
        # A missing indirect dependency can otherwise go unnoticed on a build
        # machine which has the same library installed separately.
        required = set()
        for dep in loads:
            if dep.startswith(("/System/", "/usr/lib/")):
                continue
            prefix, _, relative = dep.partition("/")
            candidates = ((base / relative).resolve() for base in bases.get(prefix, ()))
            library = next((p for p in candidates if contents in p.parents and p.is_file()), None)
            if not library:
                raise SystemExit(f"Unbundled library required by {path.name}: {dep}")
            required.add(library)
        return target[1] or target[2], required

    versions = [declared]
    pending = files.copy()
    with ThreadPoolExecutor(max_workers=4) as pool:
        while pending:
            more = set()
            for version, required in pool.map(inspect, sorted(pending)):
                versions.append(version)
                more.update(required)
            pending = more - files
            files.update(pending)
    print(f"Checked {len(files)} native files in {contents.parent.name}", flush=True)
    return min_version(versions)


def payload(role, app, work, signer=None, sdk=None):
    name, bundle_id, executable = PRODUCTS[role]
    if app.name != name + ".app" or app.is_symlink():
        raise SystemExit(f"Expected {name}.app for {role}")
    verify(app)
    contents = app / "Contents"
    with (contents / "Info.plist").open("rb") as f:
        info = plistlib.load(f)
    if info.get("CFBundleIdentifier") != bundle_id or info.get("CFBundleExecutable") != executable:
        raise SystemExit(f"Wrong application identity for {name}")
    binary = contents / "MacOS" / executable
    # Apple lipo treats every argument after -verify_arch as an architecture.
    run("/usr/bin/lipo", binary, "-verify_arch", platform.machine())
    help_runtime.reject_weights(contents)
    if role == "hub":
        help_runtime.verify(contents / "MacOS", contents / "Resources")
        if info.get("NeuralHubProtocol") != "1.0" or int(info["CFBundleVersion"]) < 8:
            raise SystemExit("Rebuild the Mac Hub with scripts/build-macos.sh first.")
        hashes = {"manager": digest(binary), "broker": digest(contents / "MacOS" / "neural-hubd"),
                  "help-runtime": digest(contents / "MacOS" / "neural-help-model")}
    else:
        symbols = subprocess.check_output(["/usr/bin/nm", "-g", binary], text=True)
        # A pre-help editor also has hub_compose. Never pair it with the
        # new service under the guise of a complete shared help kit.
        exports = {line.split()[-1] for line in symbols.splitlines() if line.strip() and " U " not in line}
        required = {"_hub_compose", "_hub_help"}
        if role != "ovp":  # Studio links the common ranker through ovp_engine.
            required.add("_hub_help_manual")
        if not required <= exports:
            raise SystemExit(f"Missing shared help SDK in {name}: {sorted(required - exports)}")
        hashes = {role: digest(binary)}
    icon = Path(info["CFBundleIconFile"]).name
    if not icon.endswith(".icns"):
        icon += ".icns"
    shutil.copyfile(contents / "Resources" / icon, work / (role + ".icns"))
    minimum = native_minimum(role, contents, info.get("LSMinimumSystemVersion", "14.0"))
    zipped = work / (role + ".zip")
    archive(app, zipped)
    entry = {
        "product": role, "version": str(info["CFBundleShortVersionString"]),
        "build": str(info["CFBundleVersion"]), "archiveSHA256": digest(zipped), "binaries": hashes,
    }
    if signer:
        run("/usr/bin/xcrun", "stapler", "validate", app)
        sdk = sdk or entry["version"] + "+" + entry["build"]
        entry["authorizations"] = {
            key: subprocess.check_output([signer, "authorize", key, sdk, app, digest], text=True).strip()
            for key, digest in hashes.items()
        }
        if not all(re.fullmatch(r"[a-f0-9]{128}", proof) for proof in entry["authorizations"].values()):
            raise SystemExit("Invalid release signature")
    return entry, minimum


def build_installer(work, output, hub, editor, minimum, identity=None):
    primary = editor or hub
    role = primary["product"]
    title = "Install " + PRODUCTS[role][0]
    app = output / (title + ".app")
    contents = app / "Contents"
    resources = contents / "Resources"
    resources.mkdir(parents=True)
    (contents / "MacOS").mkdir()
    shutil.copy2(work / "neural-setup", contents / "MacOS" / "neural-setup")
    manifest = {"format": 1, "channel": "stable" if identity else "development", "hubProtocol": "1.0", "hub": hub, "editor": editor}
    (resources / "Package.json").write_text(json.dumps(manifest, indent=2) + "\n")
    for product in (["hub", role] if editor else ["hub"]):
        for ext in [".zip", ".icns"]:
            shutil.copyfile(work / (product + ext), resources / (product + ext))
    with (contents / "Info.plist").open("wb") as f:
        plistlib.dump({
            "CFBundleName": title, "CFBundleDisplayName": title,
            "CFBundleIdentifier": "studio.neural.setup." + role + ("" if identity else ".development"),
            "CFBundlePackageType": "APPL", "CFBundleExecutable": "neural-setup",
            "CFBundleVersion": hub["build"], "CFBundleShortVersionString": hub["version"],
            "CFBundleIconFile": role + ".icns", "LSMinimumSystemVersion": minimum,
            "NSHighResolutionCapable": True,
        }, f)
    if identity:
        run("/usr/bin/codesign", "--force", "--options", "runtime", "--timestamp", "--sign", identity, app)
    else:
        run("/usr/bin/codesign", "--force", "--sign", "-", app)
    verify(app)
    return app


def include_help_files(hub, installers, manuals=None):
    """Keep the kit readable and the local helper rebuildable while offline."""
    shutil.copyfile(ROOT / "docs/Using Neural Hub.md", installers / "Using Neural Hub.md")
    guides = manuals if manuals is not None else hub / "Contents/Resources/SuiteGuides"
    if manuals is not None or guides.exists():
        suite_guides.validate(guides)
        shutil.copytree(guides, installers / "Manuals")

    # Never download during packaging. The helper build keeps the exact input.
    archive = ROOT / "target/help-runtime-source" / help_runtime.SOURCE_NAME
    if not archive.is_file() or digest(archive) != help_runtime.RUNTIME["sha256"]:
        raise SystemExit("Rebuild the local helper to restore the pinned llama.cpp source archive.")
    files = installers / "Help Source"
    for path in ("licenses/help", "tools/help-runtime"):
        (files / path).mkdir(parents=True)
    for name in help_runtime.FILES:
        shutil.copyfile(ROOT / "licenses/help" / name, files / "licenses/help" / name)
    for name in ("CMakeLists.txt", "main.cpp"):
        shutil.copyfile(ROOT / "tools/help-runtime" / name, files / "tools/help-runtime" / name)
    shutil.copyfile(archive, files / archive.name)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--hub", type=Path, required=True, help="Path to a matching Neural Hub.app")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--editors", type=Path, help="Directory containing all four signed editors")
    group.add_argument("--editor", type=Path, help="Package one signed SDK-enabled editor")
    parser.add_argument("--output", type=Path, required=True, help="New installer directory")
    parser.add_argument("--archives", action="store_true", help="Also create local ZIPs and checksums")
    parser.add_argument("--manuals", type=Path, help="Updated offline manuals for the complete kit")
    parser.add_argument("--release-signer", type=Path, help="Developer ID-signed ReleaseSigner for distribution")
    parser.add_argument("--identity", help="Developer ID Application signing identity for distribution")
    args = parser.parse_args()
    if bool(args.identity) != bool(args.release_signer) or args.identity and args.archives:
        parser.error("Distribution needs --identity and --release-signer. Archive only after notarization.")
    if args.identity:
        if platform.machine() != "arm64":
            parser.error("This distribution is built for Apple silicon.")
        PRODUCTS["hub"] = ("Neural Hub", "studio.neural.hub", "neural-manager")
    if platform.system() != "Darwin":
        parser.error("The native installer requires macOS.")
    output = args.output.absolute()
    if output.exists() or output.is_symlink():
        parser.error("Choose a new output folder to keep existing installers intact.")
    inputs = {"hub": args.hub.absolute()}
    if args.editors:
        suite_guides.validate(args.hub / "Contents/Resources/SuiteGuides")
        inputs.update({r: args.editors.absolute() / (p[0] + ".app")
                       for r, p in PRODUCTS.items() if r != "hub"})
    elif args.editor:
        role = next((r for r, p in PRODUCTS.items()
                     if r != "hub" and p[0] + ".app" == args.editor.name), None)
        if not role:
            parser.error("Unrecognized editor name.")
        inputs[role] = args.editor.absolute()
    for app in inputs.values():
        if not app.is_dir() or app.resolve() in output.resolve().parents:
            parser.error(f"Invalid input or output inside {app}")

    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent, prefix=".building-") as tmp:
        work = Path(tmp)
        installers = work / "Installers"
        installers.mkdir()
        machine = platform.machine()
        options = ["-O", "-DSUITE_DISTRIBUTION"] if args.identity else []
        run("swiftc", *options, "-swift-version", "5", "-parse-as-library", "-target",
            machine + "-apple-macosx14.0", ROOT / "apps/macos/StudioStyle.swift",
            *sorted((ROOT / "apps/installer").glob("*.swift")), "-o", work / "neural-setup")
        checksums = []
        summary = []
        hub, hub_min = payload("hub", args.hub.absolute(), work, args.release_signer)
        sdk = hub["version"] + "+" + hub["build"]
        for role, app in inputs.items():
            editor, minimum = payload(role, app, work, args.release_signer, sdk) if role != "hub" else (None, hub_min)
            minimum = min_version([hub_min, minimum, "14.0"])
            result = build_installer(work, installers, hub, editor, minimum, args.identity)
            summary.append({"product": role, "file": result.name, "minimumMacOS": minimum,
                            "version": (editor or hub)["version"], "hubRequired": role != "hub"})
            if args.archives:
                zip_path = installers / (result.stem.replace(" ", "-") + "-dev-" + machine + ".zip")
                archive(result, zip_path)
                checksums.append(digest(zip_path) + "  " + zip_path.name)
            print(f"Verified {result.name} · macOS {minimum}+ · {machine}", flush=True)
        compatibility = {"channel": "stable" if args.identity else "development", "arch": machine, "hub": hub,
                         "protocol": "1.0", "installers": summary}
        (installers / "Compatibility.json").write_text(json.dumps(compatibility, indent=2) + "\n")
        if checksums:
            (installers / "SHA256SUMS").write_text("\n".join(checksums) + "\n")
        shutil.copyfile(ROOT / "docs/Installing on Mac.md", installers / "Read Me.md")
        include_help_files(args.hub, installers, args.manuals)
        os.rename(installers, output)
    print(output)


if __name__ == "__main__":
    main()
