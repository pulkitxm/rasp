import json
import os
import pathlib
import subprocess
import sys
import time

CONFIG = ["--config", ".github/tests.toml", "--locked", "--no-run", "--message-format=json"]
CRATES = ["rasp-write", "rasp-cfamily", "rasp-dart", "rasp-infra", "rasp-kotlin", "rasp-oxc-css-parser"]
CHANGED = ["child_limits", "fmt_php", "sql_crash", "native_rules", "pipeline_around", "lint_watch", "watch", "lsp", "dart_limits", "infra_lint", "kotlin_built_in"]
TIMING = [
    ("bin:rasp", "child::tests::a_process_that_hangs_is_stopped_after_the_time_it_was_watched"),
    ("bin:rasp", "child::tests::time_in_which_rasp_itself_stood_still_stops_nobody"),
    ("bin:rasp", "lsp::pool::tests::a_process_that_works_is_not_too_long_for_the_editor"),
    ("bin:rasp", "lsp::pool::tests::a_process_that_hangs_is_too_long_for_the_editor"),
    ("bin:rasp", "watch::tests::five_hundred_changes_at_once_are_one_gathering"),
    ("bin:rasp", "watch::tests::the_wait_for_more_grows_with_the_gathering_and_ends_after_a_second"),
    ("bin:rasp", "lsp::pool::tests::looking_after_a_tool_that_hangs_is_no_work_for_the_editor"),
    ("bin:rasp", "watch::tests::a_large_change_that_pauses_for_a_moment_is_one_gathering"),
    ("bin:rasp", "child::pause_tests::a_pause_of_rasp_does_not_count_as_waiting_for_a_helper"),
    ("bin:rasp", "child::pause_tests::a_pause_of_rasp_does_not_count_as_waiting_for_a_config"),
    ("child_limits", "a_pause_of_rasp_and_its_formatter_does_not_count_as_waiting"),
    ("rasp-write", "watched::tests::a_pause_counts_as_a_short_gap_and_work_in_full"),
    ("rasp-write:watched", "a_pause_at_any_moment_sets_no_thread_back"),
    ("rasp-cfamily:pause", "a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit"),
    ("rasp-dart:pause", "a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit"),
    ("rasp-infra:pause", "a_pause_is_not_spent_on_a_file"),
    ("rasp-kotlin", "budget::tests::a_pause_is_not_spent_on_a_file_and_endless_work_stops_at_the_limit"),
    ("rasp-infra", "limit::tests"),
    ("fmt_php", "a_file_that_takes_too_long_costs_the_others_nothing"),
    ("sql_crash", "a_file_past_the_time_limit_is_named_and_costs_only_itself"),
]
GROWTH = ("bin:rasp", "fmt::tests::addresses_in_addresses_are_formatted_in_a_straight_line")
FOUND = pathlib.Path("target/steadier.json")


def build(tests=CHANGED, crates=CRATES):
    found = {}
    for words in [
        [word for name in crates for word in ("-p", name)],
        ["-p", "rasp-cli", "--bin", "rasp", *[word for name in tests for word in ("--test", name)]],
    ]:
        done = subprocess.run(["cargo", "test", *CONFIG, *words], stdout=subprocess.PIPE, text=True, check=True)
        for line in done.stdout.splitlines():
            part = json.loads(line)
            if part.get("reason") != "compiler-artifact" or not part["profile"]["test"] or not part["executable"]:
                continue
            kind, name = part["target"]["kind"][0], part["target"]["name"]
            crate = pathlib.Path(part["manifest_path"]).parent.name
            if part["manifest_path"] == str(pathlib.Path("Cargo.toml").resolve()):
                key = f"bin:{name}" if kind == "bin" else name
                crate = "."
            else:
                key = crate if kind == "lib" else f"{crate}:{name}"
                crate = f"crates/{crate}"
            found[key] = [part["executable"], crate]
    FOUND.write_text(json.dumps(found))
    print("\n".join(found))


def run(key, *words):
    program, folder = json.loads(FOUND.read_text())[key]
    manifest = {"CARGO_MANIFEST_DIR": str(pathlib.Path(folder).resolve())}
    begun = time.monotonic()
    done = subprocess.run([program, *words], cwd=folder, env=os.environ | manifest, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
    return done, time.monotonic() - begun


def rounds(key, name, count, exact=True):
    failed, times = [], []
    for _ in range(count):
        done, took = run(key, name, *(["--exact"] if exact else []))
        times.append(took)
        if done.returncode or "test result: ok. 0 passed" in done.stdout:
            failed.append(done.stdout)
    print(f"RESULT {len(failed)} of {count} rounds failed, {min(times):.1f} to {max(times):.1f} s: {key} {name}", flush=True)
    for text in failed[:3]:
        print("\n".join(f"RESULT   {line[:300]}" for line in text.splitlines() if "panicked" in line or "took" in line or "assert" in line or "0 passed" in line), flush=True)
        print(text[-3000:], flush=True)
    return len(failed)


def changed():
    bad = 0
    for key in json.loads(FOUND.read_text()):
        done, took = run(key)
        last = [line for line in done.stdout.splitlines() if line.startswith("test result")]
        print(f"RESULT {key}, {took:.0f} s, exit {done.returncode}: {' '.join(last)}", flush=True)
        if done.returncode:
            bad += 1
            print("\n".join(f"RESULT   {line[:300]}" for line in done.stdout.splitlines() if "FAILED" in line or "panicked" in line), flush=True)
            print(done.stdout[-20000:], flush=True)
    return bad


def timing(count):
    return sum(rounds(key, name, count, "::tests::" in name or "::" not in name) for key, name in TIMING)


def growth(count):
    quiet = count // 3
    bad = rounds(*GROWTH, quiet)
    spin = "import time\nend = time.time() + 7200\nwhile time.time() < end: pass"
    busy = [subprocess.Popen([sys.executable, "-c", spin]) for _ in range(os.cpu_count() or 3)]
    try:
        return bad + rounds(*GROWTH, count - quiet)
    finally:
        for process in busy:
            process.kill()


def ninth():
    subprocess.run(["git", "apply", ".github/steadier/ninth.patch"], check=True)
    chosen = pathlib.Path("target/steadier-pool")
    size = chosen.read_text() if chosen.exists() else "16"
    source = pathlib.Path("crates/rasp-write/src/start.rs")
    text = source.read_text()
    assert "const AT_ONCE: usize = 16;" in text
    source.write_text(text.replace("const AT_ONCE: usize = 16;", f"const AT_ONCE: usize = {size};"))
    print(f"RESULT the ninth change with a pool of {size} pipes", flush=True)
    build(["child_limits", "lsp", "watch", "sql_crash", "fmt_php"], ["rasp-write"])
    bad = changed()
    bad += rounds("rasp-write", "start::tests::", 40, False)
    bad += sum(rounds(key, name, 10, "::tests::" in name or "::" not in name) for key, name in TIMING if key in ("bin:rasp", "child_limits", "rasp-write", "rasp-write:watched"))
    return bad


what, *rest = sys.argv[1:]
number = int(rest[0]) if rest else 0
sys.exit(1 if {"build": build, "changed": changed, "ninth": ninth, "timing": lambda: timing(number), "growth": lambda: growth(number)}[what]() else 0)
