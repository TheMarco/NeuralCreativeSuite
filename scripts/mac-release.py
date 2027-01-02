#!/usr/bin/env python3
"""Rebuild the Mac suite against the shipping SDK and release in signed stages.

See docs/Releasing on Mac.md. Never modifies editor checkouts outside their
normal build caches, installs software, or publishes to GitHub.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import platform
import plistlib
import re
import runpy
import shutil
import subprocess
import sys
import tempfile
import time

import help_runtime
import media_notices
import suite_guides

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "scripts"
PACK = runpy.run_path(str(TOOLS / "package-installers-macos.py"))
PRODUCTS = PACK["PRODUCTS"]
PRODUCTS["hub"] = ("Neural Hub", "studio.neural.hub", "neural-manager")
REPOS = dict(chroma="NeuralChroma", vektor="Neural-Vektor", audacity="Audacity-Studio", ovp="OVP-Studio")
RELEASE = "0.2.7"
# Every editor statically links the Mac SDK that selects the signed install root.
EDITOR_BUILDS = {"vektor": ("1.2.0", "15"), "chroma": ("1.8.0", "1.8.5"),
                 "audacity": ("4.2.0", "19"), "ovp": ("0.10.0", "19")}
TEAM = "3ML6V62AF5"
WORK = Path(os.environ.get("NEURAL_RELEASE_WORK", ROOT / f"target/public-mac-{RELEASE}")).resolve()
SDK = WORK / "sdk"
BASES = WORK / "RuntimeBases"
PRODUCT = WORK / "Products"
GUIDES = WORK / "Manuals"
KIT = WORK / f"Neural Creative Suite {RELEASE}"
SETUPS = KIT / "Installers"
ARCHIVES = WORK / "Archives"
SIGNER = WORK / "ReleaseSigner"
ARCH = "arm64"
digest = PACK["digest"]


def run(*args, **options):
    subprocess.run(args, check=True, **options)


def output(*args, **options):
    return subprocess.check_output(args, text=True, **options).strip()


def info(app):
    return plistlib.loads((app / "Contents/Info.plist").read_bytes())


def repo(role):
    return Path(os.environ["SUITE_INPUTS"]).resolve() / REPOS[role]


def app_for(role):
    return (PRODUCT if role == "hub" else PRODUCT / "Editors") / (PRODUCTS[role][0] + ".app")


def installer(role):
    return SETUPS / ("Install " + PRODUCTS[role][0] + ".app")


def identity():
    ids = output("/usr/bin/security", "find-identity", "-v", "-p", "codesigning")
    found = re.findall(r'"(Developer ID Application: [^"]+ \(' + TEAM + r'\))"', ids)
    if len(found) != 1:
        raise SystemExit("Expected one valid Developer ID Application identity for the suite.")
    return found[0]


def sign(path, *extra):
    result = subprocess.run(["/usr/bin/codesign", "--force", "--options", "runtime", "--timestamp",
                             "--sign", SIGNING, *extra, path], capture_output=True, text=True)
    if result.returncode:
        raise RuntimeError(f"Couldn't sign {path.name}: {result.stderr.strip()}")


def verify(app, identifier):
    requirement = (f'anchor apple generic and certificate leaf[subject.OU] = "{TEAM}" '
                   f'and identifier "{identifier}" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists')
    run("codesign", "--verify", "--deep", "--strict", "-R=" + requirement, app)


def gatekeeper(app):
    run("xcrun", "stapler", "validate", app)
    run("spctl", "--assess", "--type", "execute", "-vv", app)


def make_signer():
    new = WORK / "ReleaseSigner.new"
    run("swiftc", "-parse-as-library", "-O", "-DSUITE_DISTRIBUTION", TOOLS / "ReleaseSigner.swift",
        ROOT / "apps/installer/Package.swift", "-o", new)
    sign(new, "--identifier", "studio.neural.release-signer")
    new.replace(SIGNER)
    pinned = re.search(r'static let publicKey = "([a-f0-9]{64})"',
                       (ROOT / "apps/installer/Package.swift").read_text())[1]
    if output(SIGNER, "public-key") != pinned:
        raise SystemExit("Release key does not match the one embedded in the clients.")


def sdk():
    run(TOOLS / "sdk.sh", "--distribution", SDK)
    make_signer()
    (WORK / "public-key.hex").write_text(output(SIGNER, "public-key") + "\n")
    run("swiftc", "-parse-as-library", "-swift-version", "5", "-DSUITE_DISTRIBUTION", "-target",
        "arm64-apple-macosx14.0", "-I", SDK, "-L", SDK, "-lhub_client",
        *(ROOT / f"apps/installer/{name}.swift" for name in ("Package", "Installation", "Recovery")),
        ROOT / "apps/macos/AppLibrary.swift", ROOT / "apps/macos/PublishedApps.swift",
        TOOLS / "CheckInstaller.swift", "-o", WORK / "CheckInstaller")


def manager():
    suite_guides.validate(GUIDES)
    run(TOOLS / "build-macos.sh", "--distribution",
        env={**os.environ, "NEURAL_HUB_MAC_DIR": str(PRODUCT), "NEURAL_HUB_SDK": str(SDK),
             "NEURAL_SUITE_GUIDES": str(GUIDES)})
    app = app_for("hub")
    mac = app / "Contents/MacOS"
    if set(p.name for p in mac.iterdir()) != {"neural-manager", "neural-hubd", "neural-help-model"}:
        raise SystemExit("Unexpected tools in the distribution build.")
    sign(mac / "neural-hubd", "--identifier", "studio.neural.hub.broker")
    sign(mac / "neural-help-model", "--identifier", "studio.neural.hub.help")
    sign(app)
    verify(app, PRODUCTS["hub"][1])
    PACK["native_minimum"]("hub", app / "Contents", info(app)["LSMinimumSystemVersion"])


def clean_copy(role):
    app = app_for(role)
    base = BASES / app.name
    if app.exists():
        raise SystemExit(f"Choose a new output directory first. Already staged: {app}")
    PACK["verify"](base)
    if info(base)["CFBundleIdentifier"] != PRODUCTS[role][1]:
        raise SystemExit(f"Wrong native runtime for {role}.")
    app.parent.mkdir(parents=True, exist_ok=True)
    # Keep optional, separately distributed converters out of the public build.
    shutil.copytree(base, app, symlinks=True, copy_function=shutil.copyfile,
                    ignore=shutil.ignore_patterns("Inkscape.app", ".DS_Store", "._*"))
    # copyfile excludes Finder metadata. Restore only the required execute bits.
    for path in app.rglob("*"):
        if path.is_symlink():
            if not path.resolve().is_relative_to(app) or not path.exists():
                raise SystemExit(f"Unexpected runtime symlink: {path}")
        elif path.is_file() and os.access(base / path.relative_to(app), os.X_OK):
            path.chmod(0o755)
    if role == "vektor":
        if digest(app / "Contents/Resources/engine/host.mjs") != digest(repo(role) / "studio/engine/host.mjs"):
            raise SystemExit("Rebuild the Vektor engine runtime from the release sources.")
        if not (app / "Contents/Resources/NativeLicenses/sources.json").is_file():
            raise SystemExit("Missing Vektor native source inventory")
    return app


def native_code(app):
    for root, _, files in os.walk(app):
        for name in files:
            file = Path(root) / name
            if file.is_symlink() or not file.is_file():
                continue
            with file.open("rb") as stream:
                if stream.read(4) in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"):
                    yield file


def dependencies(role):
    app = clean_copy(role)
    contents = app / "Contents"
    resources = contents / "Resources"
    skip = {contents / "MacOS" / PRODUCTS[role][2]}
    if role == "ovp":
        skip |= {contents / "MacOS" / n for n in ["ovp", "ovp-check", "ovp-mcp"]}
        skip.add(contents / "Frameworks/libovp_engine.dylib")
    if role == "audacity":
        skip.add(contents / "Helpers/StudioStemWorker")
        skip.add(contents / "Helpers/StudioAudioWorker.app/Contents/MacOS/StudioAudioWorker")
    def seal(path):
        if role == "vektor" and path == resources / "node":
            sign(path, "--entitlements", repo(role) / "studio/release/node.plist")
        else:
            sign(path)
    files = sorted(set(native_code(app)) - skip)
    print(f"{role}: signing {len(files)} nested executables and libraries", flush=True)
    with ThreadPoolExecutor(max_workers=3) as pool:
        list(pool.map(seal, files))
    for framework in sorted(contents.rglob("*.framework"), key=lambda p: -len(p.parts)):
        if not framework.is_symlink():
            sign(framework)
    if role == "audacity":
        helper = contents / "Helpers/StudioAudioWorker.app"
        sign(helper)
        PACK["verify"](helper)
        run(helper / "Contents/MacOS/StudioAudioWorker", "--self-test")
    if role == "vektor":
        path = resources / "VectorizerLicenses/inventory.json"
        data = json.loads(path.read_text())
        if data.get("component") != "nv-vectorize":
            raise SystemExit("Invalid vectorizer manifest")
        data["binarySHA256"] = digest(resources / "nv-vectorize")
        path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
        run("./node", repo(role) / "studio/release/smoke.mjs", cwd=resources, timeout=110)
    print(f"{role}: nested code signed", flush=True)


def relink(path, app):
    """Resolve rebuilt executables only against the already audited native bundle."""
    changes = []
    loads = output("otool", "-arch", ARCH, "-l", path)
    for rpath in re.findall(r"\bcmd LC_RPATH\s+cmdsize \d+\s+path (.*?) \(offset", loads):
        if rpath.startswith("/") and not rpath.startswith(("/usr/lib/", "/System/")):
            changes.extend(["-delete_rpath", rpath])
    for ref in re.findall(r"\bcmd LC_(?:LOAD|LOAD_UPWARD|REEXPORT)_DYLIB\s+cmdsize \d+\s+name (.*?) \(offset", loads):
        if ref.startswith(("/usr/lib/", "/System/", "@")):
            continue
        name = Path(ref).name
        if not (app / "Contents/Frameworks" / name).is_file():
            raise SystemExit(f"Missing runtime for {name}. Rebuild the native dependencies.")
        changes.extend(["-change", ref, "@rpath/" + name])
    if path.suffix == ".dylib":
        changes.extend(["-id", "@rpath/" + path.name])
    relative = "@loader_path" if path.suffix == ".dylib" else "@executable_path/../Frameworks"
    if relative not in loads:
        changes.extend(["-add_rpath", relative])
    if changes:
        run("install_name_tool", *changes, path)


def editor(role):
    root = repo(role)
    app = app_for(role)
    mac, res = app / "Contents/MacOS", app / "Contents/Resources"
    binary = mac / PRODUCTS[role][2]
    print(f"Building {app.name} from {output('git', 'rev-parse', '--short', 'HEAD', cwd=root)}", flush=True)
    shutil.copyfile(SDK / "NeuralHubHelp.html", res / "NeuralHubHelp.html")
    entitlements = []
    if role in ("chroma", "vektor"):
        directory = root / ("modernization/macos" if role == "chroma" else "studio/mac")
        target = "15.0" if role == "chroma" else "14.0"
        run("swiftc", "-O", "-swift-version", "5", "-parse-as-library", "-target",
            "arm64-apple-macosx" + target, "-I", SDK, "-L", SDK, "-lNeuralHub", "-lhub_client",
            "-framework", "Security", SDK / "MacAppLease.o", *sorted(directory.glob("*.swift")), "-o", binary.with_suffix(".new"))
        binary.with_suffix(".new").replace(binary)
        if role == "vektor":
            # Install the JS bridge alongside the signed native client, even
            # when reusing an earlier verified engine and library bundle.
            for name in ["agent-hub.mjs", "hub-tools.json", "contract.mjs", "host.mjs", "mcp.mjs"]:
                shutil.copyfile(root / "studio/engine" / name, res / "engine" / name)
        if role == "chroma":
            for name in ["AppIcon.icns", "icon.png"]:
                shutil.copyfile(root / "modernization/desktop/src-tauri/icons" / name, res / name)
    else:
        env = {**os.environ, "NEURAL_HUB_SDK": str(SDK)}
        if role == "audacity":
            directory = root / "swiftui/app"
            env["STUDIO_ENGINE_BUILD_DIR"] = str(app / "Contents/Frameworks")
            entitlements = ["--entitlements", root / "swiftui/scripts/entitlements.plist"]
        else:
            directory = root / "apps/macos"
            run("cargo", "build", "--release", "--locked", "-p", "ovp-sdk", "-p", "ovp-ffi",
                "-p", "ovp-mcp", "-p", "ovp-cli", cwd=root)
            entitlements = ["--entitlements", directory / "scripts/studio.entitlements"]
        build = ["swift", "build", "-c", "release", "--disable-automatic-resolution",
                 "-Xlinker", str(SDK / "MacAppLease.o")]
        run(*build, cwd=directory, env=env)
        built = Path(output(*build, "--show-bin-path", cwd=directory, env=env))
        shutil.copyfile(built / binary.name, binary)
        relink(binary, app)
        if role == "audacity":
            stem = app / "Contents/Helpers/StudioStemWorker"
            shutil.copyfile(built / stem.name, stem)
            relink(stem, app)
            sign(stem)
            resources = "AudacityStudio_AudacityStudio.bundle"
            shutil.copytree(built / resources, res / resources, dirs_exist_ok=True,
                            copy_function=shutil.copyfile)
            sign(res / resources)
        else:
            for name in ("ovp", "ovp-mcp", "ovp-check", "libovp_engine.dylib"):
                dest = (app / "Contents/Frameworks" if name.endswith(".dylib") else mac) / name
                shutil.copyfile(root / "target/release" / name, dest)
                relink(dest, app)
                sign(dest)
            for name in ("Studio-Help.html", "MCP-GUIDE.md"):
                shutil.copyfile(root / "OVP-Developer-Kit-v5" / name, res / name)
            run(sys.executable, root / "scripts/generate_inventory.py", "--bundle", app, cwd=root)
            for exe in ["ffmpeg", "ffprobe"]:
                run(mac / exe, "-version", env={"PATH": "/usr/bin:/bin"}, stdout=subprocess.DEVNULL)
    plist = info(app)
    if role in EDITOR_BUILDS:
        version, build_number = EDITOR_BUILDS[role]
        if plist["CFBundleShortVersionString"] != version:
            raise SystemExit(f"Wrong runtime version for {role}. Expected {version}.")
        plist["CFBundleVersion"] = build_number
    plist["LSMinimumSystemVersion"] = PACK["native_minimum"](role, app / "Contents", plist["LSMinimumSystemVersion"])
    (app / "Contents/Info.plist").write_bytes(plistlib.dumps(plist))
    sign(app, *entitlements)
    verify(app, PRODUCTS[role][1])
    print(f"Signed {app.name} · macOS {plist['LSMinimumSystemVersion']}+", flush=True)

def notarize(label, apps, profile):
    """Submit a single collection. Only staple the original matching bundles."""
    auth = ["--keychain-profile", profile]
    data = WORK / "Notary"
    data.mkdir(exist_ok=True)
    stamp = data / (label + ".json")
    archive = data / (label + ".zip")
    summary = {}
    for app in apps:
        role = next(r for r in PRODUCTS if app in (app_for(r), installer(r)))
        verify(app, PRODUCTS[role][1] if app == app_for(role) else "studio.neural.setup." + role)
        if app == app_for(role):
            binary = app / "Contents/MacOS" / info(app)["CFBundleExecutable"]
            if "_neural_app_hold_launch_lease" not in output("nm", "-U", binary):
                raise SystemExit(f"{app.name} is missing the cross-account launch lease.")
        summary[app.name] = digest(app / "Contents/MacOS" / info(app)["CFBundleExecutable"])
    if stamp.exists():
        recorded = json.loads(stamp.read_text())
        if recorded["builds"] != summary:
            raise SystemExit(f"Changed signed build. Save the prior {stamp.name} and its ZIP, then resubmit.")
        submission = recorded["id"]
    else:
        with tempfile.TemporaryDirectory(dir=data) as tmp:
            collection = Path(tmp) / label
            collection.mkdir()
            for app in apps:
                run("ditto", "--norsrc", "--noqtn", app, collection / app.name)
            PACK["archive"](collection, archive)
        print(f"Submitting {label} ({archive.stat().st_size / 1e6:.1f} MB)", flush=True)
        report = json.loads(output("xcrun", "notarytool", "submit", archive, *auth, "--output-format", "json"))
        submission = report["id"]
        stamp.write_text(json.dumps(dict(id=submission, builds=summary, sha256=digest(archive)), indent=2) + "\n")
    print(f"Apple submission {submission}", flush=True)
    status = json.loads(output("xcrun", "notarytool", "wait", submission, *auth,
                               "--timeout", "45m", "--output-format", "json"))
    print(f"{label}: {status['status']}", flush=True)
    log = data / (label + "-log.json")
    run("xcrun", "notarytool", "log", submission, *auth, log)
    if status["status"] != "Accepted" or json.loads(log.read_text()).get("sha256") != json.loads(stamp.read_text())["sha256"]:
        raise SystemExit(f"Review {log} before continuing.")
    for app in apps:
        for retry in range(4):
            if subprocess.run(["xcrun", "stapler", "staple", app]).returncode == 0:
                break
            if retry == 3:
                raise SystemExit(f"Failed to staple {app.name}. Rerun this step to reuse the accepted submission.")
            time.sleep(10 * (retry + 1))
        PACK["verify"](app)
        gatekeeper(app)


def archives():
    """Create the six customer downloads and the signed, manager-only update records."""
    ARCHIVES.mkdir(exist_ok=False)
    shutil.copyfile(SETUPS / "Read Me.md", KIT / "Read Me.md")
    rows = []
    for role, (title, _, _) in PRODUCTS.items():
        app = installer(role)
        gatekeeper(app)
        package = json.loads((app / "Contents/Resources/Package.json").read_text())
        primary = package["editor"] or package["hub"]
        name = title.replace(" ", "-")
        archive = ARCHIVES / f"Install-{name}-{primary['version']}-macOS-arm64.zip"
        with tempfile.TemporaryDirectory(dir=WORK) as tmp:
            folder = Path(tmp) / "Installers"
            folder.mkdir()
            run("ditto", "--norsrc", "--noqtn", app, folder / app.name)
            for file in ("Read Me.md", "Using Neural Hub.md", "Help Source"):
                run("ditto", "--norsrc", "--noqtn", SETUPS / file, folder / file)
            PACK["archive"](folder, archive)
        row = json.loads(output(SIGNER, "archive", role, "v" + RELEASE, archive))
        if row["sha256"] != digest(archive) or row["bytes"] != archive.stat().st_size:
            raise SystemExit("Signed archive changed during packaging.")
        rows.append(row)
        print(f"Verified {archive.name} · {row['bytes'] / 1e6:.1f} MB", flush=True)
    full = ARCHIVES / f"Neural-Creative-Suite-{RELEASE}-macOS-arm64.zip"
    PACK["archive"](KIT, full)
    with tempfile.TemporaryDirectory(dir=WORK) as tmp:
        run("ditto", "-x", "-k", full, tmp)
        unpacked = Path(tmp) / KIT.name / "Installers"
        suite_guides.validate(unpacked / "Manuals")
        for role in PRODUCTS:
            app = unpacked / installer(role).name
            verify(app, "studio.neural.setup." + role)
            gatekeeper(app)
        run(WORK / "CheckInstaller", unpacked)
    index = dict(format=1, hubProtocol="1.0", releases=rows)
    (WORK / "macos-updates.json").write_text(json.dumps(index, indent=2, ensure_ascii=False) + "\n")
    (ARCHIVES / "SHA256SUMS").write_text("".join(f"{digest(file)}  {file.name}\n"
                                                  for file in sorted(ARCHIVES.glob("*.zip"))))
    print(f"Verified suite, signed update records and checksums in {WORK}")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("step", choices=["sdk", "prepare", "build", "notarize-apps", "package",
                                         "notarize-installers", "verify", "archive"])
    parser.add_argument("products", nargs="*", help="Optional products for prepare/build")
    parser.add_argument("--keychain-profile", default=os.environ.get("NOTARY_PROFILE"),
                        help="Stored notarytool profile name, defaults to NOTARY_PROFILE")
    args = parser.parse_args()
    if args.step.startswith("notarize-") and not args.keychain_profile:
        parser.error("Provide --keychain-profile or set NOTARY_PROFILE for notarization.")
    if platform.system() != "Darwin" or platform.machine() != ARCH:
        parser.error("Build the Mac release on Apple silicon.")
    if args.products and (args.step not in ("prepare", "build") or not set(args.products) <= PRODUCTS.keys()):
        parser.error("Specify product names only with prepare or build.")
    os.chdir(ROOT)
    WORK.mkdir(parents=True, exist_ok=True)
    SIGNING = identity()
    if args.step == "sdk":
        sdk()
    if args.step == "prepare":
        for product in args.products or REPOS:
            if product != "hub":
                dependencies(product)
    if args.step == "build":
        for product in args.products or PRODUCTS:
            if product == "hub":
                manager()
            else:
                editor(product)
    if args.step == "notarize-apps":
        notarize("Applications", [app_for(role) for role in PRODUCTS], args.keychain_profile)
    if args.step == "package":
        run(sys.executable, TOOLS / "package-installers-macos.py", "--hub", app_for("hub"),
            "--editors", PRODUCT / "Editors", "--output", SETUPS, "--identity", SIGNING,
            "--release-signer", SIGNER, "--manuals", GUIDES)
        media_notices.include(SETUPS / "Help Source")
    if args.step == "notarize-installers":
        notarize("Installers", [installer(role) for role in PRODUCTS], args.keychain_profile)
    if args.step == "verify":
        for role in PRODUCTS:
            for bundle in [app_for(role), installer(role)]:
                gatekeeper(bundle)
        run(WORK / "CheckInstaller", SETUPS)
    if args.step == "archive":
        archives()
