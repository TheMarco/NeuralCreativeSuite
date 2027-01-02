"""Include the media component notices and unchanged Symphonia source in release kits."""
from hashlib import sha256
import os
from pathlib import Path
import shutil
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def include(destination):
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    output = destination / "licenses/media"
    output.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(ROOT / "licenses/media/Notices.txt", output / "Notices.txt")
    for package in tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]:
        if package["name"].split("-")[0] != "symphonia":
            continue
        filename = f"{package['name']}-{package['version']}.crate"
        source = next((p for p in cache.glob("*/" + filename)
                       if sha256(p.read_bytes()).hexdigest() == package["checksum"]), None)
        if source is None:
            raise ValueError(f"Run cargo fetch --locked to restore the matching source for {filename}")
        shutil.copyfile(source, output / filename)
