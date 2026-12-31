import json, os, shutil, subprocess, sys, time
from pathlib import Path

H = Path(sys.argv[1]) / "hostile"
R, MAGO = sys.argv[2], sys.argv[3]
SIZES = list(map(int, sys.argv[4:]))
GOOD = "<?php\n\ndeclare(strict_types=1);\n\neval('a();');\n"
TICK = os.sysconf("SC_CLK_TCK")


def nested(opening, closing, depth):
    return f"<?php\n$a = {opening * depth}1{closing * depth};\n"


def blocks(opening, closing, depth):
    return f"<?php\n{opening * depth}{closing * depth}\n"


def files(k):
    return {
        "operators": "<?php\n$a = $b" + " . $b" * 20000 * k + ";\n",
        "calls": "<?php\n$a" + "->b()" * 20000 * k + ";\n",
        "brackets": nested("[", "]", 20000 * k),
        "round": nested("(", ")", 20000 * k),
        "closures": nested("fn($x) => f(", ")", 2000 * k),
        "not": nested("!", "", 20000 * k),
        "braces": blocks("{", "}", 10000 * k),
        "ifs": blocks("if ($a) {", "}", 5000 * k),
        "elses": "<?php\nif ($a) {}" + " else if ($a) {}" * 5000 * k + "\n",
        "functions": blocks("function a() {", "}", 3000 * k),
        "open": blocks("if ($a) { while (1) { [", "", 5000 * k),
        "types": "<?php\nfunction a(" + "?" * 10000 * k + "int $a) {}\n",
        "comment": "<?php\n/** @param " + "array<" * 5000 * k + "int $a */\nfunction a($a) {}\n",
    }


for k in SIZES:
    for name, text in files(k).items():
        folder = H / f"{name}{k}"
        (folder / ".git").mkdir(parents=True)
        (folder / "a.php").write_text(text)
        (folder / "b.php").write_text(GOOD)
        (folder / "rasp.toml").write_text("[limits]\ntimeout = 20\n")
        env = {**os.environ, "NO_COLOR": "1", "RASP_NO_DAEMON": "1"}
        if MAGO != "-":
            env["RASP_MAGO"] = MAGO
        out, err = folder.with_suffix(".out"), folder.with_suffix(".err")
        start = time.time()
        own = 0
        with out.open("wb") as one, err.open("wb") as two:
            child = subprocess.Popen(
                [R, "lint", "--no-cache", "--output-format", "json", "."],
                cwd=folder, env=env, stdout=one, stderr=two,
            )
            while child.poll() is None:
                try:
                    stat = Path(f"/proc/{child.pid}/stat").read_text().rpartition(")")[2].split()
                    own = (int(stat[11]) + int(stat[12])) / TICK
                except (OSError, IndexError):
                    pass
                if time.time() - start > 400:
                    child.kill()
                time.sleep(0.05)
        took = time.time() - start
        try:
            report = json.loads(out.read_text())
            found = report["diagnostics"]
            rules = {}
            for one in found:
                rules[one["rule"]] = rules.get(one["rule"], 0) + 1
            top = sorted(rules.items(), key=lambda pair: -pair[1])[:4]
            good = any(one["path"] == "b.php" for one in found)
            failed = [str(one)[:200] for one in report["failed"]]
        except ValueError:
            top, good, failed = "no report", False, []
        print(
            f"{name}{k} code {child.returncode} wall {took:.1f}s own cpu {own:.1f}s"
            f" b.php {good} {top} failed {failed}",
            flush=True,
        )
        shutil.rmtree(folder)
