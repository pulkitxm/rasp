import os, pathlib, signal, subprocess, sys, tempfile, time
name, rasp = sys.argv[1], os.path.abspath(sys.argv[2])

def run(file, line, count, limit, pause):
    root = pathlib.Path(tempfile.mkdtemp())
    (root / "rasp.toml").write_text(f"[limits]\ntimeout = {limit}\n")
    (root / file).write_text(line * count)
    begun = time.time()
    done = subprocess.Popen([rasp, "fmt", "--check", file], cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env={**os.environ, "RASP_NO_CACHE": "1", "NO_COLOR": "1"})
    if pause:
        time.sleep(pause)
        running = done.poll() is None
        os.kill(done.pid, signal.SIGSTOP)
        time.sleep(limit * 1.5)
        os.kill(done.pid, signal.SIGCONT)
        if not running:
            print("RESULT it had already ended")
    text = done.communicate()[0].decode("utf-8", "replace")
    return time.time() - begun, done.returncode, text

for file, line in (("A.kt", "val a=1\n"), ("a.c", "int  a;\n")):
    count, took = 20_000, 0
    while took < 4 and count < 20_000_000:
        count *= 2
        took, code, text = run(file, line, count, 600, 0)
    limit = int(took * 1.5) + 2
    print(f"RESULT {name} {file}: {count} lines, {took:.1f} s without a pause, exit {code}", flush=True)
    for _ in range(3):
        _, code, text = run(file, line, count, limit, took / 2)
        print(f"RESULT {name} {file}: limit {limit} s, paused {limit * 1.5:.0f} s, exit {code}: {text.strip()[:110]!a}", flush=True)
