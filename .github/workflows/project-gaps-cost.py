import json
import os
import pathlib
import subprocess
import sys
import time

packages, files, layers, needs = (int(value) for value in sys.argv[3:7])
folder = pathlib.Path(sys.argv[2])
width = packages // layers
for at in range(packages):
    layer = at // width
    below = [f"p{(layer - 1) * width + (at * 7 + step) % width}" for step in range(needs)] if layer else []
    home = folder / "packages" / f"p{at}"
    (home / "src").mkdir(parents=True)
    manifest = {"name": f"p{at}", "dependencies": {name: "*" for name in below}}
    (home / "package.json").write_text(json.dumps(manifest))
    for number in range(files):
        (home / "src" / f"m{number}.js").write_text(f"export const value{number} = {at};\n" * 40)
(folder / "package.json").write_text('{"name": "root", "private": true, "workspaces": ["packages/*"]}')
(folder / "package-lock.json").write_text("{}")
(folder / "rasp.toml").write_text('[tasks.test]\nrun = "true"\ncache = true\nworkspaces = true\n')
(folder / ".gitignore").write_text(".rasp\n")
git = ["git", "-c", "user.name=Dev", "-c", "user.email=dev@example.com"]
for args in (["init", "-q"], ["add", "-A"], ["commit", "-qm", "start"]):
    subprocess.run([*git, *args], cwd=folder, check=True)
time.sleep(4)


def timed(binary, *args):
    env = {**os.environ, "NO_COLOR": "1", "RASP_NO_DAEMON": "1"}
    start = time.perf_counter()
    done = subprocess.run([binary, *args], cwd=folder, env=env, capture_output=True, text=True)
    took = time.perf_counter() - start
    lines = [line for line in (done.stdout + done.stderr).splitlines() if "task test" in line or "not cached:" in line]
    return took, lines[-1] if lines else done.stderr[-200:]


for binary in sys.argv[1].split(","):
    print(f"== {binary}: {packages} packages, {files} files each, {layers} layers, {needs} dependencies each")
    subprocess.run([binary, "cache", "clean"], cwd=folder, capture_output=True)
    print("plan, nothing cached  %.3fs  %s" % timed(binary, "plan", "test"))
    print("run, nothing cached   %.3fs  %s" % timed(binary, "run", "test"))
    for _ in range(3):
        print("run, all cached       %.3fs  %s" % timed(binary, "run", "test"))
    change = folder / "packages" / f"p{packages - 1}" / "src" / "m0.js"
    change.write_text(f"export const other = {time.time()};\n")
    print("run, last changed     %.3fs  %s" % timed(binary, "run", "test"))
    change = folder / "packages" / "p0" / "src" / "m0.js"
    change.write_text(f"export const other = {time.time()};\n")
    print("run, first changed    %.3fs  %s" % timed(binary, "run", "test"))
