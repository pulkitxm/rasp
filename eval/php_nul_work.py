import json, os, shutil, subprocess, sys, time
from pathlib import Path
D = Path(sys.argv[1])
R, M = Path(sys.argv[2]), Path(sys.argv[3])
H = b"<?php\n\ndeclare(strict_types=1);\n\n"
E = b"eval('a();');\n$l = array(1);\n"
CASES = {
    "between": H + E + b"\0\n" + E,
    "after_code": H + E + b"echo 1;\0\n" + E,
    "in_name": H + b"$a\0b = 1;\n" + E,
    "single_quotes": H + b"$a = 'x\0y';\n" + E,
    "double_quotes": H + b"$a = \"x\0y\";\n" + E,
    "heredoc": H + b"$a = <<<T\nx\0y\nT;\n" + E,
    "comment": H + b"// x\0y\n" + E,
    "block_comment": H + b"/* x\0y */\n" + E,
    "docblock": H + b"/** @param int\0 $a */\nfunction a($a) { return $a; }\n" + E,
    "html": b"<p>\0</p>\n" + H + E,
    "at_end": H + E + b"\0",
    "late": H + b"// " + b"x" * 9000 + b"\n$a = 'x\0y';\n" + E,
    "late_code": H + b"// " + b"x" * 9000 + b"\n" + E + b"\0\n" + E,
    "only": b"\0" * 64,
    "original": b"<?php\n\0\0$a = \"\0\";\n",
}
env = {**os.environ, "NO_COLOR": "1"}
env.pop("RASP_MAGO", None)
top = D / "nul"
shutil.rmtree(top, ignore_errors=True)
def place(offset, text):
    before = text[:offset]
    return before.count(b"\n") + 1, offset - (before.rfind(b"\n") + 1) + 1
for name, text in CASES.items():
    made = {}
    for who in ("rasp", "mago"):
        folder = top / f"{name}-{who}"
        (folder / ".git").mkdir(parents=True)
        (folder / "a.php").write_bytes(text)
        (folder / "good.php").write_bytes(H + E)
        start = time.time()
        if who == "rasp":
            done = subprocess.run([R, "lint", "--no-cache", "--output-format", "json", "."], cwd=folder, env=env, capture_output=True, timeout=120)
            report = json.loads(done.stdout)
            found = sorted((f["path"], f["line"], f["column"], f["rule"].removeprefix("mago/")) for f in report["diagnostics"])
            extra = [f["message"] for f in report.get("failed", [])]
        else:
            done = subprocess.run([M, "lint", "--reporting-format", "json", "a.php", "good.php"], cwd=folder, env=env, capture_output=True, timeout=120)
            found, extra = [], []
            for issue in json.loads(done.stdout or b"{}").get("issues", []):
                span = next(a for a in issue["annotations"] if a["kind"] == "Primary")["span"]
                file = Path(span["file_id"]["name"]).name
                body = (folder / file).read_bytes()
                found.append((file, *place(span["start"]["offset"], body), issue.get("code") or "?"))
            found.sort()
            extra = done.stderr.decode(errors="replace").splitlines()[:2]
        took = time.time() - start
        if who == "rasp":
            fix = subprocess.run([R, "lint", "--no-cache", "--fix", "."], cwd=folder, env=env, capture_output=True, timeout=120)
        else:
            fix = subprocess.run([M, "lint", "--fix", "a.php", "good.php"], cwd=folder, env=env, capture_output=True, timeout=120)
        made[who] = (found, done.returncode, extra, (folder / "a.php").read_bytes(), (folder / "good.php").read_bytes(), fix.returncode, took)
    r, m = made["rasp"], made["mago"]
    print(f"{name}: findings {'same' if r[0] == m[0] else 'DIFFERENT'} {len(r[0])}, a.php fix {'same' if r[3] == m[3] else 'DIFFERENT'} changed={r[3] != text}, good fix {'same' if r[4] == m[4] else 'DIFFERENT'} changed={r[4] != H + E}, codes rasp {r[1]}/{r[5]} mago {m[1]}/{m[5]}, {r[6]:.1f}s {m[6]:.1f}s")
    print("   a.php:", [f[1:] for f in r[0] if f[0] == "a.php"], "| failed:", r[2])
    if r[0] != m[0]:
        print("   mago :", [f for f in m[0] if f not in r[0]], "| only rasp:", [f for f in r[0] if f not in m[0]], m[2])
    if r[3] != m[3]:
        print("   rasp fixed:", r[3][-120:], "\n   mago fixed:", m[3][-120:])
shutil.rmtree(top)
