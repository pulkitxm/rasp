import os, pathlib, statistics, subprocess, sys, tempfile, time
NAMES = [pathlib.Path(name).resolve() for name in sys.argv[1:]]
BODY = {
    "kt": "class A%N(val name: String, val size: Int) {\n    fun load%M(path: String, limit: Int = %M): List<String> {\n        val found = mutableListOf<String>()\n        for (part in path.split(\"/\")) if (part.length > limit) found.add(part.trim().lowercase()) else found.add(name + part)\n        return found.filter { it.isNotEmpty() }.map { it + size }.sortedBy { it.length }\n    }\n}\n",
    "c": "static int load_%M(const char *path, size_t size, int limit) {\n  int found = 0;\n  for (size_t i = 0; i < size && path[i] != 0; i++) { if (path[i] == '/' || (path[i] > 'a' && limit > %M)) found += compute(path, i, size - i, limit * 2 + %M, found); }\n  return found ? found : -1;\n}\n",
    "dart": "class A%N_%M {\n  final String name; final int size;\n  A%N_%M(this.name, {required this.size});\n  List<String> load(String path, {int limit = %M}) {\n    return path.split('/').where((part) => part.length > limit).map((part) => '$name$part'.toLowerCase()).toList()..sort((a, b) => a.length.compareTo(b.length));\n  }\n}\n",
    "proto": "message A%M {\n  string name = 1;\n  int32 size = 2;\n  repeated string parts = 3;\n  map<string, int64> limits = 4;\n  enum Kind { KIND_UNSPECIFIED = 0; KIND_FIRST = 1; }\n  Kind kind = 5;\n}\n",
    "tf": "variable \"a%N_%M\" {\n  type = object({ name = string, size = number })\n  default = { name = \"a\", size = %M }\n  description = \"The size of ${var.b}\"\n}\n",
}
HEADS = {"proto": "syntax = \"proto3\";\npackage p%N;\n"}
RUNS = [("kt", "fmt --check"), ("c", "fmt --check"), ("proto", "lint"), ("dart", "fmt --check")]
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
        words = command.split()
        times = {binary: [] for binary in NAMES}
        for turn in range(60):
            for binary in (NAMES if turn % 2 else NAMES[::-1]):
                with tempfile.TemporaryDirectory() as cache:
                    begun = time.perf_counter()
                    subprocess.run([binary, *words, "."], cwd=root, capture_output=True, env={**os.environ, "RASP_CACHE_DIR": cache, "RASP_NO_CACHE": "1"})
                    times[binary].append(time.perf_counter() - begun)
        base = times[NAMES[0]]
        for binary in NAMES:
            own = times[binary]
            apart = [100 * (statistics.median(own) / statistics.median(base) - 1), 100 * (min(own) / min(base) - 1)]
            print(f"RESULT {kind} {command} {binary.name}: median {statistics.median(own) * 1000:.0f} ms {apart[0]:+.1f}%, least {min(own) * 1000:.0f} ms {apart[1]:+.1f}%", flush=True)
