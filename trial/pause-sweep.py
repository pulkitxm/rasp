import os, pathlib, signal, subprocess, sys, tempfile, time
name, rasp = sys.argv[1], os.path.abspath(sys.argv[2])
KINDS = {
    "Dart": ("fmt --check", "a.dart", "", "var  a{n} = ff(aaaaaaaaaaaaaaa(bbbbbbbbbbbbbbbb, cccccccccccccc(ddddddddddddd, eeeeeeeeeeeee)), (x) => gggggggggggggg(x, hhhhhhhhhhhhhh, [1, 2, 3]));\n", {}),
    "TFLint": ("lint", "main.tf", "", 'variable "a{n}" {{\n  type = string\n}}\n', {}),
}

def run(kind, count, limit, pause):
    command, file, head, line, more = KINDS[kind]
    root = pathlib.Path(tempfile.mkdtemp())
    files = {**more, "rasp.toml": f"[limits]\ntimeout = {limit}\nmemory = 12000\n", file: head + "".join(line.format(n=n) for n in range(count))}
    for path, text in files.items():
        (root / path).parent.mkdir(exist_ok=True)
        (root / path).write_text(text)
    begun = time.time()
    done = subprocess.Popen([rasp, *command.split(), file], cwd=root, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env={**os.environ, "RASP_NO_CACHE": "1", "NO_COLOR": "1", "RASP_NO_DAEMON": "1"})
    if pause:
        time.sleep(pause)
        if done.poll() is not None:
            print("RESULT it had already ended")
        else:
            os.kill(done.pid, signal.SIGSTOP)
            time.sleep(limit * 1.5)
            os.kill(done.pid, signal.SIGCONT)
    text = done.communicate()[0].decode("utf-8", "replace")
    took = time.time() - begun
    subprocess.run(["rm", "-rf", root])
    slow = [line for line in text.splitlines() if "timed out" in line or "took" in line or "time limit" in line or "too long" in line]
    return took, done.returncode, (slow or text.strip().splitlines()[-2:] or [""])

for kind in KINDS:
    run(kind, 10, 600, 0)
    count, took = 5_000, 0
    size = len(KINDS[kind][3]) + 4
    while took < 3 and count * 2 * size < 10_000_000:
        count *= 2
        took, code, shown = run(kind, count, 600, 0)
    limit = int(took * 1.5) + 2
    print(f"RESULT {name} {kind}: {count} items, {took:.1f} s without a pause, exit {code}: {' / '.join(shown)[:160]!a}", flush=True)
    for part in range(1, 10):
        _, code, shown = run(kind, count, limit, took * part / 10)
        print(f"RESULT {name} {kind}: limit {limit} s, paused {limit * 1.5:.0f} s after {part * 10} %, exit {code}: {' / '.join(shown)[:160]!a}", flush=True)
