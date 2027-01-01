import json, os, subprocess, sys, tempfile, threading, time
from pathlib import Path

rounds, workers, minutes = int(sys.argv[1]), int(sys.argv[2]), float(sys.argv[3])
states = sys.argv[4:]
SUITE, TEST = os.environ.get("SUITE_AND_TEST", "watch first_look::a_script_that_is_saved_while_the_first_look_waits_is_checked_before_it_ends").split()
test = [json.loads(Path("target/tests.json").read_text())["rust-suites"]["rasp-cli::" + SUITE]["binary-path"]]
print("test program", test, flush=True)
end = time.time() + minutes * 60
lock = threading.Lock()
took = {state: [] for state in states}
failed = {state: [] for state in states}
stop = threading.Event()


described = []


def describe(state, top):
    with lock:
        if len(described) >= 6:
            return
        described.append(state)
    listed = [line.split(None, 2) for line in subprocess.run(["ps", "-axo", "pid=,ppid=,command="], capture_output=True, text=True).stdout.splitlines()]
    below = {str(top)}
    for _ in range(9):
        below |= {pid for pid, parent, _ in listed if parent in below}
    lines = [f"STUCK {state}: what runs 25 s after the start"]
    lines += [f"  {pid} under {parent}: {command[:150]}" for pid, parent, command in listed if pid in below]
    pipes = subprocess.run(["lsof", "-nP", "-a", "-p", ",".join(below), "-d", "0-60"], capture_output=True, text=True).stdout
    lines += ["  " + line for line in pipes.splitlines() if " PIPE " in line or line.startswith("COMMAND")]
    for pid, parent, command in listed:
        if pid in below and " watch" in command and "rasp" in command.split()[0]:
            lines.append(subprocess.run(["sample", pid, "1", "-mayDie"], capture_output=True, text=True).stdout[:6000])
    with lock:
        print("\n".join(lines), flush=True)


def once(state, names):
    program, _, wide = state.partition("+")
    env = os.environ | {"RASP_UNDER_TEST": str(Path(program).resolve()), "WIDE": str(Path("target/wide.dylib").resolve()) if wide else "", "WIDE_DELAY": "4000" if wide == "wide" else "0"}
    started = time.time()
    run = subprocess.Popen([test[0], *names, "--test-threads=1"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    late = threading.Timer(25, describe, [state, run.pid])
    late.start()
    stdout, stderr = run.communicate()
    late.cancel()
    done = subprocess.CompletedProcess(names, run.returncode, stdout, stderr)
    return time.time() - started, done


def pairs(worker):
    for number in range(rounds // workers):
        if time.time() > end:
            return
        found = {}
        both = [threading.Thread(target=lambda state=state: found.update({state: once(state, ["--exact", TEST])})) for state in states]
        for thread in both:
            thread.start()
        for thread in both:
            thread.join()
        with lock:
            for state, (seconds, done) in found.items():
                took[state].append(seconds)
                if "1 passed" not in done.stdout:
                    failed[state].append(seconds)
                    print(f"FAILED {state} worker {worker} round {number} after {seconds:.1f} s at {time.strftime('%H:%M:%S')}\n{done.stdout[-400:]}\n{done.stderr[-1500:]}", flush=True)
            if len(took[states[0]]) % 50 == 0:
                print("so far", {state: (len(took[state]), len(failed[state])) for state in states}, flush=True)


def neighbours():
    while not stop.is_set():
        for state in states:
            once(state, ["first_look::", "--skip", TEST] if SUITE == "watch" else ["--exact", TEST])


def writes():
    while not stop.is_set():
        with tempfile.TemporaryDirectory() as folder:
            subprocess.run(["cp", "-R", "src", "tests", folder], check=False)


load = [subprocess.Popen(["yes"], stdout=subprocess.DEVNULL) for _ in range(os.cpu_count())]
print(os.cpu_count(), "cores", flush=True)
beside = [threading.Thread(target=work) for work in (neighbours, writes)]
workers_ = [threading.Thread(target=pairs, args=(worker,)) for worker in range(workers)]
for thread in beside + workers_:
    thread.start()
for thread in workers_:
    thread.join()
stop.set()
print("load", os.getloadavg())
for one in load:
    one.terminate()
for state in states:
    times = sorted(took[state])
    at = lambda part: times[min(len(times) - 1, int(part * len(times)))]
    print(f"RESULT {state}: {len(failed[state])} of {len(times)} failed; seconds: median {at(.5):.1f}, 99 percent {at(.99):.1f}, longest {times[-1]:.1f}")
for thread in beside:
    thread.join()
