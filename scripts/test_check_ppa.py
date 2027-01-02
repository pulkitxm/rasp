import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlparse

SCRIPT = Path(__file__).resolve().parent / "check-ppa.py"
VERSION = "9.9.9-1~ubuntu24.04"
BUILT = {"amd64": "Successfully built", "arm64": "Successfully built"}
PUBLISHED = ("noble/amd64", "Published")


class Launchpad:
    def __init__(
        self, rounds, accepted=True, rejected=False, outages=0, published=None
    ):
        self.rounds = rounds
        self.published = published
        self.accepted = accepted
        self.rejected = rejected
        self.outages = outages
        self.asked = 0

    def answer(self, url, base):
        query = {name: values[0] for name, values in parse_qs(url.query).items()}
        operation = query["ws.op"]
        if operation == "getPublishedSources":
            assert query["version"] == VERSION and query["exact_match"] == "true"
            return [{"self_link": f"{base}/source"}] if self.accepted else []
        if operation == "getPackageUploads":
            assert url.path == "/ubuntu/noble" and query["status"] == "Rejected"
            return [{"display_version": VERSION}] if self.rejected else []
        if operation == "getPublishedBinaries":
            assert query["binary_name"] == "rasp" and query["version"] == VERSION
            assert query["exact_match"] == "true"
            return self.binaries(base)
        states = self.rounds[min(self.asked, len(self.rounds) - 1)]
        self.asked += 1
        return [
            {
                "arch_tag": arch,
                "buildstate": state,
                "web_link": f"https://launchpad/{arch}",
            }
            for arch, state in states.items()
        ]

    def binaries(self, base):
        now = self.asked - 1
        if self.published is None:
            built = self.rounds[min(now, len(self.rounds) - 1)]
            states = [
                (f"noble/{arch}", "Published")
                for arch, state in built.items()
                if state == "Successfully built"
            ]
        else:
            states = self.published[min(now, len(self.published) - 1)]
        return [
            {
                "distro_arch_series_link": f"{base}/ubuntu/{place}",
                "binary_package_version": VERSION,
                "status": state,
            }
            for place, state in states
        ]


def page(entries, url, base):
    query = {name: values[0] for name, values in parse_qs(url.query).items()}
    start = int(query.get("ws.start", 0))
    body = {"start": start, "entries": entries[start : start + 2]}
    if start + 2 < len(entries):
        following = urlencode({**query, "ws.start": start + 2})
        body["next_collection_link"] = f"{base}{url.path}?{following}"
    return body


def check(launchpad, minutes="1"):
    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            if launchpad.outages:
                launchpad.outages -= 1
                self.send_response(503)
                self.end_headers()
                return
            base = f"http://127.0.0.1:{self.server.server_port}"
            url = urlparse(self.path)
            body = json.dumps(page(launchpad.answer(url, base), url, base))
            self.send_response(200)
            self.end_headers()
            self.wfile.write(body.encode())

        def log_message(self, *_):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory() as folder:
        sources = Path(folder) / "ppa"
        sources.mkdir()
        (sources / f"rasp_{VERSION}_source.changes").write_text(
            f"Format: 1.8\nArchitecture: source\nVersion: {VERSION}\nDistribution: noble\n"
        )
        (sources / f"rasp_{VERSION}.dsc").write_text("Architecture: amd64 arm64\n")
        summary = Path(folder) / "summary"
        result = subprocess.run(
            [
                sys.executable,
                SCRIPT,
                sources,
                "--minutes",
                minutes,
                "--every",
                "0.01",
            ],
            env={
                **os.environ,
                "RASP_LAUNCHPAD_API": f"http://127.0.0.1:{server.server_port}",
                "GITHUB_STEP_SUMMARY": str(summary),
                "no_proxy": "127.0.0.1",
            },
            capture_output=True,
            text=True,
            timeout=60,
            check=False,
        )
        server.shutdown()
        server.server_close()
        return result, summary.read_text()


class CheckPpa(unittest.TestCase):
    def test_waits_until_every_build_is_done(self):
        launchpad = Launchpad(
            [
                {},
                {"amd64": "Needs building", "arm64": "Needs building"},
                {"amd64": "Successfully built", "arm64": "Currently building"},
                {"amd64": "Successfully built", "arm64": "Successfully built"},
            ],
            outages=2,
        )
        result, summary = check(launchpad)
        self.assertEqual(result.returncode, 0, result)
        self.assertEqual(launchpad.asked, 4)
        self.assertIn(f"built rasp {VERSION}", summary)

    def test_a_build_that_failed_fails_the_check(self):
        for state in ("Failed to build", "Failed to upload", "Chroot problem"):
            launchpad = Launchpad([{"amd64": "Successfully built", "arm64": state}])
            result, summary = check(launchpad)
            self.assertEqual(result.returncode, 1, result)
            self.assertIn(f"{VERSION} arm64: {state}, https://launchpad/arm64", summary)
            self.assertNotIn(f"built rasp {VERSION}", summary)

    def test_a_failed_build_that_is_retried_passes(self):
        launchpad = Launchpad(
            [
                {"amd64": "Currently building", "arm64": "Failed to build"},
                {"amd64": "Successfully built", "arm64": "Needs building"},
                {"amd64": "Successfully built", "arm64": "Successfully built"},
            ]
        )
        result, _ = check(launchpad)
        self.assertEqual(result.returncode, 0, result)

    def test_waits_until_every_built_package_is_published(self):
        launchpad = Launchpad(
            [BUILT],
            published=[
                [],
                [("noble/amd64", "Published"), ("noble/arm64", "Pending")],
                [("noble/amd64", "Published"), ("noble/arm64", "Published")],
            ],
        )
        result, summary = check(launchpad)
        self.assertEqual(result.returncode, 0, result)
        self.assertEqual(launchpad.asked, 3)
        self.assertIn(
            f"built rasp {VERSION} and published it for amd64 and arm64", summary
        )

    def test_a_built_package_that_is_never_published_fails_the_check(self):
        for other, said in (
            (("noble/arm64", "Pending"), "Pending"),
            (("noble/arm64", "Deleted"), "Deleted"),
            (("jammy/arm64", "Published"), "no package in the archive"),
            (("noble/arm64v9", "Published"), "no package in the archive"),
        ):
            launchpad = Launchpad([BUILT], published=[[PUBLISHED, other]])
            result, summary = check(launchpad, "0.005")
            self.assertEqual(result.returncode, 1, result)
            self.assertIn(
                f"{VERSION} arm64: built but not published, {said} after", summary
            )
            self.assertNotIn("amd64: built but", summary)

    def test_a_package_that_a_later_upload_replaced_was_published(self):
        launchpad = Launchpad(
            [BUILT], published=[[PUBLISHED, ("noble/arm64", "Superseded")]]
        )
        result, _ = check(launchpad, "0.005")
        self.assertEqual(result.returncode, 0, result)

    def test_a_variant_must_be_built_but_not_published(self):
        published = [[PUBLISHED, ("noble/arm64", "Published")]]
        for state, code in (("Successfully built", 0), ("Failed to build", 1)):
            launchpad = Launchpad([{**BUILT, "amd64v3": state}], published=published)
            result, summary = check(launchpad)
            self.assertEqual(result.returncode, code, result)
            self.assertEqual("amd64v3: Failed to build" in summary, bool(code))

    def test_a_failed_build_is_not_waited_for_in_the_archive(self):
        launchpad = Launchpad(
            [{"amd64": "Successfully built", "arm64": "Failed to build"}],
            published=[[PUBLISHED]],
        )
        result, _ = check(launchpad)
        self.assertEqual(result.returncode, 1, result)
        self.assertEqual(launchpad.asked, 1)

    def test_every_page_of_an_answer_is_read(self):
        builds = {**BUILT, "amd64v3": "Failed to build"}
        result, summary = check(Launchpad([builds]))
        self.assertEqual(result.returncode, 1, result)
        self.assertIn("amd64v3: Failed to build", summary)
        older = [("jammy/amd64", "Published"), ("jammy/arm64", "Published")]
        newest = [PUBLISHED, ("noble/arm64", "Published")]
        result, _ = check(Launchpad([BUILT], published=[older + newest]), "0.005")
        self.assertEqual(result.returncode, 0, result)

    def test_an_architecture_that_is_never_built_fails_the_check(self):
        result, summary = check(Launchpad([{"amd64": "Successfully built"}]), "0.005")
        self.assertEqual(result.returncode, 1, result)
        self.assertIn("arm64: no build yet after", summary)

    def test_a_rejected_upload_fails_the_check_at_once(self):
        result, summary = check(Launchpad([{}], accepted=False, rejected=True))
        self.assertEqual(result.returncode, 1, result)
        self.assertIn("rejected the upload", summary)

    def test_an_upload_that_launchpad_lost_fails_the_check(self):
        result, summary = check(Launchpad([{}], accepted=False), "0.005")
        self.assertEqual(result.returncode, 1, result)
        self.assertIn("has not accepted the upload", summary)

    def test_a_launchpad_that_never_answers_fails_the_check(self):
        result, summary = check(Launchpad([{}], outages=10**6), "0.005")
        self.assertEqual(result.returncode, 1, result)
        self.assertIn("did not answer", summary)

    def test_a_folder_without_sources_fails_the_check(self):
        with tempfile.TemporaryDirectory() as folder:
            result = subprocess.run(
                [sys.executable, SCRIPT, folder], timeout=60, check=False
            )
        self.assertEqual(result.returncode, 1)


if __name__ == "__main__":
    unittest.main()
