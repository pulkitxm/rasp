import os, pathlib, statistics, subprocess, sys, tempfile, time
sys.path.insert(0, "scripts")
import bench
BASE, HEAD = (pathlib.Path(name).resolve() for name in sys.argv[1:3])
BODY = {
    "kt": "class A%N(val name: String, val size: Int) {\n    fun load%M(path: String, limit: Int = %M): List<String> {\n        val found = mutableListOf<String>()\n        for (part in path.split(\"/\")) if (part.length > limit) found.add(part.trim().lowercase()) else found.add(name + part)\n        return found.filter { it.isNotEmpty() }.map { it + size }.sortedBy { it.length }\n    }\n}\n",
    "c": "static int load_%M(const char *path, size_t size, int limit) {\n  int found = 0;\n  for (size_t i = 0; i < size && path[i] != 0; i++) { if (path[i] == '/' || (path[i] > 'a' && limit > %M)) found += compute(path, i, size - i, limit * 2 + %M, found); }\n  return found ? found : -1;\n}\n",
    "dart": "class A%N_%M {\n  final String name; final int size;\n  A%N_%M(this.name, {required this.size});\n  List<String> load(String path, {int limit = %M}) {\n    return path.split('/').where((part) => part.length > limit).map((part) => '$name$part'.toLowerCase()).toList()..sort((a, b) => a.length.compareTo(b.length));\n  }\n}\n",
    "proto": "message A%M {\n  string name = 1;\n  int32 size = 2;\n  repeated string parts = 3;\n  map<string, int64> limits = 4;\n  enum Kind { KIND_UNSPECIFIED = 0; KIND_FIRST = 1; }\n  Kind kind = 5;\n}\n",
    "tf": "variable \"a%N_%M\" {\n  type = object({ name = string, size = number })\n  default = { name = \"a\", size = %M }\n  description = \"The size of ${var.b}\"\n}\n",
}
HEADS = {"proto": "syntax = \"proto3\";\npackage p%N;\n"}
RUNS = [("kt", "fmt --check"), ("c", "fmt --check"), ("dart", "fmt --check"), ("dart", "lint"), ("proto", "lint"), ("tf", "lint"), ("kt", "lint")]
for kind, command in RUNS:
    with tempfile.TemporaryDirectory() as folder:
        root = pathlib.Path(folder)
        (root / "rasp.toml").write_text("")
        if kind == "dart":
            (root / "pubspec.yaml").write_text("name: a\nenvironment:\n  sdk: ^3.5.0\n")
        if kind == "proto":
            (root / "buf.yaml").write_text("version: v2\n")
        for file in range(240):
            inner = root / (f"lib/p{file}" if kind in ("dart", "proto", "tf") else f"p{file}")
            inner.mkdir(parents=True)
            text = HEADS.get(kind, "") + "".join(BODY[kind].replace("%M", str(part)) for part in range(40))
            (inner / f"A{file}.{kind}").write_text(text.replace("%N", str(file)))
        few = [str(path.relative_to(root)) for path in sorted(root.rglob(f"*.{kind}"))[:12]]
        words = command.split()
        counts, times = {}, {BASE: [], HEAD: []}
        for binary in (BASE, HEAD):
            with tempfile.TemporaryDirectory() as cache:
                bench.run([binary, *words, *few], root, pathlib.Path(cache))
                counts[binary] = min(bench.instructions([binary, *words, *few], root, pathlib.Path(cache), 1, False) or 1 for _ in range(3))
        for turn in range(24):
            for binary in ((BASE, HEAD) if turn % 2 else (HEAD, BASE)):
                with tempfile.TemporaryDirectory() as cache:
                    begun = time.perf_counter()
                    shown = subprocess.run([binary, *words, "."], cwd=root, capture_output=True, env={**os.environ, "RASP_CACHE_DIR": cache, "RASP_NO_CACHE": "1"})
                    times[binary].append(time.perf_counter() - begun)
        before, after = counts[BASE], counts[HEAD]
        slow = [statistics.median(times[binary]) for binary in (BASE, HEAD)]
        least = [min(times[binary]) for binary in (BASE, HEAD)]
        print(f"RESULT {kind} {command}: {before} to {after} instructions {100 * (after / before - 1):+.2f}%, 240 files median {slow[0] * 1000:.0f} to {slow[1] * 1000:.0f} ms {100 * (slow[1] / slow[0] - 1):+.1f}%, least {least[0] * 1000:.0f} to {least[1] * 1000:.0f} ms, exit {shown.returncode}", flush=True)
