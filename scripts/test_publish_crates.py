import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from email.utils import formatdate
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts/publish-crates.sh"
METADATA = json.loads(
    subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        timeout=300,
    ).stdout
)
PACKAGES = {package["name"]: package for package in METADATA["packages"]}
NEW = 15

CARGO = r"""
import json, os, sys, urllib.error, urllib.request
api = os.environ["RASP_CRATES_API"]
if sys.argv[1] == "metadata":
    print(open(os.environ["METADATA"]).read())
    sys.exit(0)
if sys.argv[1:4] != ["publish", "--locked", "-p"] or len(sys.argv) != 5:
    sys.exit(f"unexpected arguments: {sys.argv[1:]}")
request = urllib.request.Request(f"{api}/{sys.argv[4]}", method="PUT")
try:
    print(urllib.request.urlopen(request).read().decode())
except urllib.error.HTTPError as refused:
    sys.exit("error: " + refused.read().decode())
"""

DATE = r"""
import os, subprocess, sys, urllib.request
if sys.argv[1:] == ["-u", "+%s"]:
    print(urllib.request.urlopen(os.environ["RASP_CRATES_API"] + "/clock").read().decode())
else:
    sys.exit(subprocess.run([os.environ["REAL_DATE"], *sys.argv[1:]]).returncode)
"""

SLEEP = r"""
import os, sys, urllib.request
url = f"{os.environ['RASP_CRATES_API']}/clock/{sys.argv[1]}"
urllib.request.urlopen(urllib.request.Request(url, method="PUT")).read()
"""


class Registry:
    def __init__(self, known, packages, new=5, refill=600):
        self.known = set(known)
        self.packages = packages
        self.new = new
        self.refill = refill
        self.free = float(new)
        self.now = self.filled = int(time.time())
        self.versions = set()
        self.order = []
        self.waits = []
        self.stop_after = None
        self.hidden = set()

    def publish(self, name):
        if self.stop_after is not None and len(self.order) >= self.stop_after:
            return 500, "failed to publish to registry, the connection was lost"
        package = self.packages[name]
        for dep in package["dependencies"]:
            if dep["kind"] == "dev" and dep["req"] == "*":
                continue
            if dep.get("path") and dep["name"] not in self.versions:
                return (
                    400,
                    f"failed to select a version for the requirement `{dep['name']}`",
                )
        if name in self.versions:
            return (
                400,
                f"crate {name}@{package['version']} already exists on crates.io index",
            )
        if name not in self.known:
            self.free = min(
                self.new, self.free + (self.now - self.filled) / self.refill
            )
            self.filled = self.now
            if self.free < 1:
                until = formatdate(
                    self.now + (1 - self.free) * self.refill, usegmt=True
                )
                return 429, (
                    "failed to publish to registry at https://crates.io\n\nCaused by:\n  the remote server "
                    "responded with an error (status 429 Too Many Requests): You have published too many new "
                    f"crates in a short period of time. Please try again after {until} and see "
                    "https://crates.io/docs/rate-limits for more details."
                )
            self.free -= 1
        self.known.add(name)
        self.versions.add(name)
        self.order.append(name)
        return 200, f"Published {name}"

    def answer(self, method, parts):
        if parts[0] == "clock":
            if method == "PUT":
                self.waits.append(int(parts[1]))
                self.now += int(parts[1])
            return 200, str(self.now)
        if method == "PUT":
            return self.publish(parts[0])
        name, version = parts
        known = name in self.versions - self.hidden
        found = known and version == self.packages[name]["version"]
        return (200 if found else 404), ""


@unittest.skipIf(os.name == "nt", "the release runs this script on Linux")
class Publish(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.work = Path(folder.name)
        self.bin = self.work / "bin"
        self.bin.mkdir()
        for name, text in (("cargo", CARGO), ("date", DATE), ("sleep", SLEEP)):
            tool = self.bin / name
            tool.write_text(f"#!{sys.executable} -I\n{text}")
            tool.chmod(0o755)

    def serve(self, packages=PACKAGES, new=NEW):
        names = sorted(packages)
        registry = Registry(names[new:], packages)

        class Handler(BaseHTTPRequestHandler):
            def reply(self):
                status, text = registry.answer(
                    self.command, self.path.strip("/").split("/")
                )
                self.send_response(status)
                self.end_headers()
                self.wfile.write(text.encode())

            do_GET = do_PUT = reply

            def log_message(self, *_):
                pass

        server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.api = f"http://127.0.0.1:{server.server_port}"
        (self.work / "metadata.json").write_text(
            json.dumps({"packages": list(packages.values())})
        )
        return registry

    def start(self, **more):
        return subprocess.run(
            ["bash", str(SCRIPT)],
            env={
                **os.environ,
                "PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}",
                "CARGO_REGISTRY_TOKEN": "none",
                "METADATA": str(self.work / "metadata.json"),
                "NO_PROXY": "127.0.0.1",
                "no_proxy": "127.0.0.1",
                "RASP_CRATES_API": self.api,
                "REAL_DATE": shutil.which("date"),
                **more,
            },
            capture_output=True,
            text=True,
            timeout=300,
            check=False,
        )

    def test_every_crate_is_published_through_the_rate_limit(self):
        registry = self.serve()
        run = self.start()
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertEqual(sorted(registry.order), sorted(PACKAGES))
        self.assertEqual(registry.order[-1], "rasp-cli")
        self.assertEqual(len(registry.waits), NEW - 5, registry.waits)
        self.assertLessEqual(max(registry.waits), 616, registry.waits)

    def test_a_second_start_goes_on_where_the_first_one_stopped(self):
        registry = self.serve()
        registry.stop_after = 12
        first = self.start()
        self.assertEqual(first.returncode, 1, first.stdout + first.stderr)
        self.assertEqual(len(registry.order), 12, registry.order)
        registry.stop_after = None
        second = self.start()
        self.assertEqual(second.returncode, 0, second.stdout + second.stderr)
        self.assertEqual(sorted(registry.order), sorted(PACKAGES))
        self.assertEqual(second.stdout.count("is on crates.io"), 12, second.stdout)

    def test_a_crate_that_the_api_does_not_show_yet_does_not_stop_a_second_start(self):
        registry = self.serve(new=0)
        registry.versions = {"rasp-write"}
        registry.hidden = {"rasp-write"}
        run = self.start()
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertEqual(len(registry.order), len(PACKAGES) - 1)

    def test_a_limit_that_never_ends_stops_the_script(self):
        registry = self.serve()
        registry.free = registry.new = 0
        run = self.start(RASP_PUBLISH_ATTEMPTS="2")
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn("rerun this job later", run.stderr)

    def test_crates_that_wait_for_each_other_are_named(self):
        def package(name, other, kind):
            dep = {"name": other, "kind": kind, "req": "=0.1.0", "path": f"/{other}"}
            return {"name": name, "version": "0.1.0", "dependencies": [dep]}

        packages = {
            "one": package("one", "two", None),
            "two": package("two", "one", "dev"),
        }
        registry = self.serve(packages, new=0)
        run = self.start()
        self.assertEqual(run.returncode, 1, run.stdout + run.stderr)
        self.assertIn("crates wait for each other: one two one", run.stderr)
        self.assertEqual(registry.order, [])


if __name__ == "__main__":
    unittest.main()
