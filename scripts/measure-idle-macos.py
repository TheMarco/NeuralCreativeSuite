"""Five-minute idle run of one isolated built broker with the manager closed."""
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time

suite = Path(os.environ.get("NEURAL_HUB_MAC_DIR", "dist/Neural Creative Suite"))
mac = suite.resolve() / "Neural Hub.app/Contents/MacOS"
with tempfile.TemporaryDirectory(prefix="hub-idle-") as profile:
    env = dict(os.environ, NEURAL_HUB_DEV_ROOT=profile)
    subprocess.run([mac / "xtask", "enroll"], env=env, check=True, stdout=subprocess.DEVNULL)
    with subprocess.Popen([mac / "neural-hubd"], env=env) as proc:
        rss = []
        cpu = []
        started = time.monotonic()
        try:
            for n in range(60):
                time.sleep(max(0, started + 5 * n + 1 - time.monotonic()))
                sample = subprocess.check_output(
                    ["ps", "-p", str(proc.pid), "-o", "rss=,%cpu="], text=True
                ).split()
                rss.append(float(sample[0]) / 1024)
                cpu.append(float(sample[1]))
            proc.wait(timeout=30)
            elapsed = time.monotonic() - started
            if proc.returncode != 0 or elapsed < 300:
                raise RuntimeError("Broker did not exit cleanly at idle timeout")
            print(f"{elapsed:.1f} s · {len(cpu)} samples · mean CPU {statistics.mean(cpu):.3f}%")
            print(f"RSS MiB · median {statistics.median(rss):.2f} · p95 {sorted(rss)[56]:.2f} · max {max(rss):.2f}")
        finally:
            if proc.poll() is None:
                proc.terminate()
