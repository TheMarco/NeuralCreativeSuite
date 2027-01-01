"""Check the real editor executable against a private kit. No release output.

This stages just the desktop executable for an enrollment test. Native engines,
DLLs, license notices and any sidecars still belong in the editor's release kit.
"""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile
import tomllib

sys.dont_write_bytecode = True
import desktop_kit as kit

UI = {"audacity": "desktop", "chroma": "modernization/desktop",
      "vektor": "studio/desktop", "ovp": "apps/desktop"}


def run(work, role, checkout):
    ui = checkout / UI[role]
    version = json.loads((ui / "src-tauri/tauri.conf.json").read_bytes())["version"]
    sdk = work / "SDK"
    public = kit.public(work / "desktop.pem")
    if (sdk / "test-public-key.txt").read_text().strip() != public:
        raise ValueError("This SDK and test installer do not belong to the same build.")
    target = work / "editor-target"
    env = dict(os.environ, NEURAL_HUB_SDK=str(sdk), CARGO_TARGET_DIR=str(target))
    if kit.WIN and role == "ovp":
        # The Windows media stack is UCRT64. Build the *same* SDK for the
        # editor's GNU ABI. Keep the manager and its runtime on MSVC.
        compiler = sp.check_output(["rustc", "-vV"], encoding="utf-8")
        if "host: x86_64-pc-windows-gnu" not in compiler:
            raise ValueError("Run the OVP integration step inside UCRT64.")
        kit.invoke(["cargo", "build", "--release", "--locked", "-p", "hub-client"],
                   env=dict(env, HUB_RELEASE_KEY=public, HUB_DESKTOP_TESTING="1"))
        shutil.copy2(target / "release/libhub_client.a", sdk)
    else:
        # The C bridge is a Rust static library. Linking another Rust stdlib
        # build into the host can duplicate rust_eh_personality.
        pin = tomllib.loads((kit.ROOT / "rust-toolchain.toml").read_text())
        env["RUSTUP_TOOLCHAIN"] = pin["toolchain"]["channel"]
        compiler = sp.check_output(["rustc", "-vV"], cwd=ui / "src-tauri", env=env)
        if compiler != (sdk / "rustc.txt").read_bytes():
            raise ValueError("Build the editor and SDK with the same Rust compiler and target.")
    name = kit.BINS[role]
    sp.run(["cargo", "build", "--locked", "--release", "--features",
            "tauri/custom-protocol", "--bin", name], cwd=ui / "src-tauri", env=env, check=True)
    with tempfile.TemporaryDirectory(dir=work.parent) as temp:
        stage = Path(temp)
        exe = name + kit.SUFFIX
        copy = stage / exe
        shutil.copy2(target / "release" / exe, copy)
        if kit.WIN and role == "ovp":
            # GNU imports the WebView2 loader at startup. Stage it exactly
            # as OVP's own package_windows.sh does, including in the receipt.
            shutil.copy2(target / "release/WebView2Loader.dll", stage)
        kit.add_editor(work, role, version, stage)
        kit.invoke([work / "Installer" / kit.SETUP, "--test-install"], timeout=120)
        installed = kit.binary(kit.installed_root(work), role)
        kit.invoke([installed, "--check-neural-hub"], timeout=45)
        wrong = sp.run([copy, "--check-neural-hub"], timeout=45)
        if wrong.returncode != 1:
            raise ValueError(f"Expected an explicit refusal for the unenrolled copy, got {wrong.returncode}.")
        kit.invoke([installed, "--check-neural-hub"], timeout=45)
    print(f"Verified {role} {version} and refused an identical, unenrolled copy.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument("editor", choices=UI)
    parser.add_argument("checkout", type=Path)
    args = parser.parse_args()
    run(args.work.resolve(), args.editor, args.checkout.resolve())
