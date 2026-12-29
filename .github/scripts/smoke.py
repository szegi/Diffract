"""Start a built Diffract with two files and check that it compares them.

    python smoke.py <path-to-executable> [screenshot.png]

The app writes the summary of its latest comparison to DIFFRACT_SMOKE_FILE,
so a pass means the window opened, the UI ran, and the engine answered.
"""
import json
import os
import subprocess
import sys
import tempfile
import time

exe = os.path.abspath(sys.argv[1])
shot = sys.argv[2] if len(sys.argv) > 2 else None
work = tempfile.mkdtemp()
left, right, out = (os.path.join(work, n) for n in ("a b.json", "zażółć.json", "summary.json"))
with open(left, "w", encoding="utf-8") as f:
    f.write('{"city": "Kraków", "n": 1, "same": [1, 2]}')
with open(right, "w", encoding="utf-8") as f:
    f.write('{"same": [1, 2], "n": 2, "city": "Kraków", "new": true}')

app = subprocess.Popen([exe, left, right], env={**os.environ, "DIFFRACT_SMOKE_FILE": out})
result = None
try:
    for _ in range(90):
        time.sleep(1)
        if app.poll() is not None:
            sys.exit(f"The app exited early with code {app.returncode}")
        try:
            with open(out, encoding="utf-8") as f:
                data = json.load(f)
        except (OSError, ValueError):
            continue
        if data.get("ok"):
            result = data["summary"]
            break
    if shot and result:
        time.sleep(3)
        cmd = {"darwin": ["screencapture", "-x", shot], "linux": ["import", "-window", "root", shot]}.get(sys.platform)
        if cmd:
            subprocess.run(cmd, check=False)
finally:
    app.terminate()

if not result:
    sys.exit("No comparison result within 90 seconds")
print("Summary:", result)
if (result["added"], result["modified"], result["total"]) != (1, 1, 2):
    sys.exit("Unexpected comparison result")
print("Smoke test passed")
