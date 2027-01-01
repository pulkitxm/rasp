import os, pathlib, statistics, subprocess, sys, tempfile, time
with tempfile.TemporaryDirectory() as folder:
    root = pathlib.Path(folder)
    flows = root / ".github/workflows"
    flows.mkdir(parents=True)
    for number in range(40):
        steps = "".join(f"      - run: make {number} {step}\n" for step in range(30))
        (flows / f"w{number}.yml").write_text("on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n" + steps)
    fake = root / "shellcheck"
    fake.write_text("#!/bin/sh\necho '[]'\n")
    fake.chmod(0o755)
    times = {state: [] for state in sys.argv[1:]}
    for number in range(40):
        for state in sys.argv[1:][:: 1 if number % 2 else -1]:
            started = time.time()
            done = subprocess.run([os.path.abspath(state), "lint", ".", "--no-cache"], cwd=root, env=os.environ | {"RASP_SHELLCHECK": str(fake)}, capture_output=True, text=True)
            times[state].append(time.time() - started)
            if number == 0:
                print(state, done.returncode, done.stdout[-200:], done.stderr[-300:])
    for state, all_ in times.items():
        print(f"RESULT lint of 40 workflows, {state}: median {statistics.median(all_) * 1000:.0f} ms, best {min(all_) * 1000:.0f}")
