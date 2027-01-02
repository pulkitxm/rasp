import json, os, pathlib, re, struct, subprocess, sys, threading

exe, place = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2]).resolve()
data = bytearray(exe.read_bytes())
optional = struct.unpack_from("<I", data, 0x3C)[0] + 24
assert struct.unpack_from("<H", data, optional)[0] == 0x20B
print("released program reserves", struct.unpack_from("<Q", data, optional + 72)[0] // 1024, "KiB")
project = place / "project"
project.mkdir(parents=True)
(project / "a.py").write_text("import os\nx=1\n")
(project / "b.md").write_text("# Teh title\n\n- a\n")
(project / "c.js").write_text("debugger;\nlet a=1\n")
(project / "rasp.toml").write_text('preset = "recommended"\n')
env = {**os.environ, "RASP_NO_DAEMON": "1"}


def plain(*args):
    def run(program):
        done = subprocess.run([program, *args], cwd=project, env=env, capture_output=True, timeout=120)
        return done.returncode, *(re.sub(rb'"durationMs": [0-9.]+|in [0-9.]+\S*s\b', b"", out) for out in (done.stdout, done.stderr))
    return run


def talk(args, messages, wanted, read, write):
    def run(program):
        child = subprocess.Popen([program, *args], cwd=project, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        timer = threading.Timer(60, child.terminate)
        timer.start()
        answers = {}
        try:
            for message in messages:
                write(child.stdin, message)
            while not wanted <= answers.keys():
                answer = read(child.stdout)
                if answer is None:
                    break
                if "method" in answer and answer["method"] == "textDocument/publishDiagnostics":
                    shown = answer["params"]
                    if shown["diagnostics"]:
                        answers[shown["uri"][-4:]] = sorted({str(one.get("source")) for one in shown["diagnostics"]})
                elif "id" in answer and "method" not in answer:
                    answers[answer["id"]] = "error" if "error" in answer or answer.get("result", {}) and isinstance(answer.get("result"), dict) and answer["result"].get("isError") else "answered"
        except OSError:
            pass
        finally:
            timer.cancel()
            child.stdin.close()
            child.terminate()
            child.wait()
        return sorted((str(key), str(value)) for key, value in answers.items())
    return run


def framed_read(stream):
    size = 0
    while line := stream.readline().strip():
        if line.lower().startswith(b"content-length:"):
            size = int(line.split(b":")[1])
    return json.loads(stream.read(size)) if size else None


def framed_write(stream, message):
    text = json.dumps({"jsonrpc": "2.0", **message}).encode()
    stream.write(b"Content-Length: %d\r\n\r\n" % len(text) + text)
    stream.flush()


def line_read(stream):
    line = stream.readline()
    return json.loads(line) if line.strip() else None


def line_write(stream, message):
    stream.write(json.dumps({"jsonrpc": "2.0", **message}).encode() + b"\n")
    stream.flush()


uri = project.as_uri()
opened = [{"method": "textDocument/didOpen", "params": {"textDocument": {"uri": f"{uri}/{name}", "languageId": kind, "version": 1, "text": (project / name).read_text()}}} for name, kind in [("a.py", "python"), ("b.md", "markdown"), ("c.js", "javascript")]]
format_it = {"id": 2, "method": "textDocument/formatting", "params": {"textDocument": {"uri": f"{uri}/a.py"}, "options": {"tabSize": 4, "insertSpaces": True}}}
editor = [{"id": 1, "method": "initialize", "params": {"processId": None, "rootUri": uri, "workspaceFolders": [{"uri": uri, "name": "p"}], "capabilities": {}}}, {"method": "initialized", "params": {}}, *opened, format_it]
tools = [{"id": at, "method": "tools/call", "params": {"name": name, "arguments": {}}} for at, name in enumerate(["check", "lint", "spell", "rules", "context"], 3)]
agent = [{"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}}, {"method": "notifications/initialized"}, {"id": 2, "method": "tools/list"}, *tools]
control = place / "control.exe"
(place / "control.rs").write_text("fn main() { let held = std::hint::black_box([1u8; 300 << 10]); println!(\"{}\", held.iter().map(|one| *one as usize).sum::<usize>()); }")
subprocess.run(["rustc", "-o", control, place / "control.rs"], check=True)
for size in [1024, 512, 256, 64]:
    other = bytearray(control.read_bytes())
    at = struct.unpack_from("<I", other, 0x3C)[0] + 24
    struct.pack_into("<QQ", other, at + 72, size * 1024, 4096)
    changed = place / f"control{size}.exe"
    changed.write_bytes(other)
    print("control that needs 300 KiB, at", size, "KiB: exit", hex(subprocess.run([changed], capture_output=True).returncode & 0xFFFFFFFF))
ways = {
    "--help": plain("--help"),
    "lint --help": plain("lint", "--help"),
    "check": plain("check", "--format", "json"),
    "lint": plain("lint", "--format", "json"),
    "spell": plain("spell", "--format", "json"),
    "fmt --check": plain("fmt", "--check"),
    "config": plain("config", "migrate", "--dry-run"),
    "editor server": talk(["lsp"], editor, {1, 2, "a.py", "b.md", "c.js"}, framed_read, framed_write),
    "MCP server": talk(["mcp"], agent, {1, 2, 3, 4, 5, 6, 7}, line_read, line_write),
}
sizes = [1024, 768, 640, 512, 448, 384, 320, 288, 256, 224, 192, 160, 128, 112, 96, 80, 64]
for name, way in ways.items():
    expected, least, seen = None, None, ""
    for size in sizes:
        struct.pack_into("<Q", data, optional + 72, size * 1024)
        struct.pack_into("<Q", data, optional + 80, 4096)
        folder = place / f"{size}"
        folder.mkdir(exist_ok=True)
        program = folder / "rasp.exe"
        if not program.exists():
            program.write_bytes(data)
            written = program.read_bytes()
            print("reserve of", program.parent.name, "is", struct.unpack_from("<Q", written, optional + 72)[0] // 1024)
        try:
            answer = way(str(program))
        except subprocess.TimeoutExpired:
            answer = "no answer"
        if expected is None:
            expected = answer
            print(f"{name}: at 1024 KiB {str(answer)[:90]}")
        if answer != expected:
            seen = str(answer)[:200]
            break
        least = size
    print(f"{name}: same answer down to {least} KiB; below it {seen}", flush=True)
