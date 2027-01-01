"""Test *public* setup and the five installed applications on disposable native runners."""
import argparse
from pathlib import Path
import json
import os
import struct
import subprocess as sp
import sys
import tempfile
import time

sys.dont_write_bytecode = True
import desktop_kit as kit
from desktop_editor import check_vektor

SYSTEM = "windows" if kit.WIN else "linux"
DATA = Path(os.environ["LOCALAPPDATA"] if kit.WIN else os.getenv("XDG_DATA_HOME", Path.home() / ".local/share"))
ROOT = DATA / "NeuralHub"
PINS = Path(__file__).with_name("desktop-sources.json")


def ready(work):
    if ROOT.exists():
        raise RuntimeError("This check requires a clean account")
    if not (work / "Installer" / kit.SETUP).is_file():
        raise ValueError("Missing installer")
    print("Fresh account. Ready for GUI setup.")


def linux_gui(work):
    import gi
    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi, GLib

    def nodes(item):
        yield item
        for n in range(item.get_child_count()):
            child = item.get_child_at_index(n)
            if child:
                yield from nodes(child)

    def control(app, name, wait=60, *, activate=True, text=False):
        end = time.monotonic() + wait
        seen = set()
        while time.monotonic() < end:
            if app.poll() is not None:
                raise RuntimeError(f"Window closed before {name}, code {app.returncode}")
            try:
                desktop = Atspi.get_desktop(0)
                for i in range(desktop.get_child_count()):
                    window = desktop.get_child_at_index(i)
                    if not window or window.get_process_id() != app.pid:
                        continue
                    for item in nodes(window):
                        title = (item.get_name() or "").strip().rstrip("…")
                        if title:
                            seen.add(title[:110])
                        if text:
                            if (title == name or ("Text" in item.get_interfaces()
                                    and name in Atspi.Text.get_text(item, 0, -1))) and app.poll() is None:
                                return
                            continue
                        if (item.get_role_name() == "push button" and title == name
                                and item.get_state_set().contains(Atspi.StateType.ENABLED)):
                            if not activate:
                                return
                            if item.do_action(0):
                                print("Selected", name, flush=True)
                                return
            except GLib.Error:
                pass
            time.sleep(.25)
        raise RuntimeError(f"Missing {name}. Seen: {sorted(seen)[:50]}")

    ready(work)
    app = sp.Popen([work / "Installer" / kit.SETUP])
    try:
        control(app, "Install")
        control(app, "Close", 240)
        if app.wait(timeout=10) != 0:
            raise RuntimeError("Linux setup did not exit successfully")
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=10)
    manager = kit.binary(ROOT)
    shortcut = DATA / "applications/studio.neural.hub.desktop"
    if f'Exec="{manager}"' not in shortcut.read_text():
        raise RuntimeError("Wrong application menu target")
    app = sp.Popen([manager])
    try:
        for item in ("Manage connections", "Add MCP server", "Go online", "Close", "Local AI",
                     "Read license", "Done", "Apps", "Set up local AI", "Check for Updates"):
            control(app, item, activate=item not in ("Go online", "Set up local AI"))
        control(app, "No local updates found. Go online in Settings to check the website.",
                text=True, activate=False)
        print("Installed Hub opened the provider directory, offline prompt, model license and updates.")
    finally:
        if app.poll() is None:
            app.terminate()
            app.wait(timeout=10)


def ping_chroma(worker):
    env = dict(os.environ, GEGL_PATH=str(worker.parent / "gegl-0.4"), BABL_PATH=str(worker.parent / "babl-0.1"))
    env.pop("LD_LIBRARY_PATH", None)
    # A worker can answer a ping even when one of its importers failed to load.
    # The Linux staging step gives every GEGL and babl module its own
    # $ORIGIN/../lib search path. Require it to work without a global override.
    if sys.platform == "linux":
        env["LC_ALL"] = "C"
        modules = []
        for group in ("gegl-0.4", "babl-0.1"):
            plugins = sorted((worker.parent / group).glob("*.so"))
            if not plugins:
                raise ValueError(f"No image plug-ins installed in {group}")
            modules.extend(plugins)
        if not any(p.name == "pdf-load.so" for p in modules):
            raise ValueError("Missing the PDF loader")
        unresolved = {}
        for plugin in modules:
            result = sp.run(["ldd", plugin], env=env, capture_output=True, timeout=15)
            if result.returncode or b"not found" in result.stdout + result.stderr:
                missing = [line.strip() for line in (result.stdout + result.stderr).splitlines() if b"not found" in line]
                unresolved[plugin.name] = missing or result.stderr[:300]
        if unresolved:
            raise ValueError(f"Unresolved image plug-in libraries: {unresolved}")
        print("Checked dependencies for", len(modules), "installed image plug-ins including PDF", flush=True)
    ping = json.dumps(dict(protocol=1, requestId="test", session="smoke", command="session.ping",
                           arguments={})).encode()
    response = sp.run([worker], input=struct.pack("<II", len(ping), 0) + ping,
                      env=env, capture_output=True, timeout=45)
    if response.returncode or b"load error:" in response.stderr.lower():
        raise ValueError(f"Image engine failed to load a module: {response.stderr[:1200]}")
    reply = response.stdout
    length, _ = struct.unpack("<II", reply[:8])
    if not json.loads(reply[8:8 + length]).get("ok"):
        raise ValueError("No response from the image engine")


def installed(work):
    pins = json.loads(PINS.read_bytes())
    receipts = json.loads((ROOT / "desktop.json").read_bytes())
    if set(receipts) != set(pins) or set(receipts) != {"hub", *kit.BINS}:
        raise ValueError("Incomplete enrollment")
    for role, receipt in receipts.items():
        package = work / "Installer/Packages" / role
        raw = receipt["manifest"].encode()
        manifest = json.loads(raw)
        pin = pins[role]
        if (raw != (package / "manifest.json").read_bytes()
                or bytes.fromhex(receipt["signature"]) != (package / "manifest.sig").read_bytes()
                or manifest["channel"] != "stable" or manifest["os"] != SYSTEM or manifest["package"] != role
                or manifest["version"] != f"{pin['version']}+build.{pin['build']}"):
            raise ValueError(f"Unexpected installed record for {role}")
        executable = kit.binary(ROOT, role)
        folder = ROOT / "packages" / (role + "-" + kit.sha256(raw).hexdigest()[:24])
        for relative, expected in manifest["files"].items():
            if kit.digest(folder / relative) != expected:
                raise ValueError(f"Damaged installed file: {role} {relative}")
        print("Validated", role, manifest["version"], len(manifest["files"]), "installed files", flush=True)
        if role == "hub":
            continue
        outside = package / "payload" / executable.relative_to(folder)
        if kit.digest(outside) != kit.digest(executable):
            raise ValueError("Test requires the identical, unenrolled editor")
        sp.run([executable, "--check-neural-hub"], check=True, timeout=60)
        result = sp.run([outside, "--check-neural-hub"], timeout=60)
        if result.returncode != 1:
            raise ValueError(f"Expected an explicit refusal for the loose {role} copy, got {result.returncode}")
        sp.run([executable, "--check-neural-hub"], check=True, timeout=60)
        print("Authenticated", role, "before and after refusing its identical unregistered copy", flush=True)
        if role == "vektor":
            with tempfile.TemporaryDirectory() as tmp:
                check_vektor(executable, Path(tmp))
        elif role == "chroma":
            worker, = folder.rglob("gimp-next-worker" + kit.SUFFIX)
            ping_chroma(worker)
        elif role == "audacity":
            worker, = folder.rglob("studio-stems" + kit.SUFFIX)
            sp.run([worker, "--self-test"], check=True, timeout=120)
        elif role == "ovp":
            for app in ("ovp", "ovp-mcp"):
                sp.run([executable.with_name(app + kit.SUFFIX), "--help"], check=True, timeout=45,
                       stdout=sp.DEVNULL)
            docs = folder if kit.WIN else folder / "share/doc/ovp-studio"
            for file in ("Studio-Help.html", "MCP-GUIDE.md", "THIRD_PARTY_NOTICES.md"):
                if not (docs / file).is_file():
                    raise ValueError(f"Missing {file}")
    print("Complete native release check passed", flush=True)


if __name__ == "__main__":
    if os.environ.get("GITHUB_ACTIONS") != "true" or os.environ.get("SUITE_DISPOSABLE") != "1":
        raise SystemExit("Only run this test on a fresh hosted runner")
    p = argparse.ArgumentParser()
    p.add_argument("action", choices=["ready", "manager", "linux", "installed"])
    p.add_argument("folder", type=Path)
    args = p.parse_args()
    if args.action == "manager":
        print(kit.binary(ROOT))
    else:
        {"linux": linux_gui, "installed": installed, "ready": ready}[args.action](args.folder.resolve())
