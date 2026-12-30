import json
import sys
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import next_intl

PAGE = """<!doctype html><html lang="{lang}"><head><title>Shop</title>
<link rel="alternate" hreflang="de" href="/de"/><script>var hidden = 1;</script></head>
<body><h1>{title}</h1><a href="/{lang}/cart">Cart</a><a href="https://example.com/x">Away</a>
<img alt="A  tea &amp; pot" src="/tea.png"></body></html>"""


class Shop(BaseHTTPRequestHandler):
    def do_GET(self):
        lang = "de" if self.path.startswith("/de") or "lang=de" in (self.headers.get("Cookie") or "") else "en"
        if self.path == "/old":
            self.send_response(307)
            self.send_header("Location", "/en/cart")
            self.end_headers()
            return
        if self.path.endswith("/gone"):
            self.send_response(404)
            self.end_headers()
            return
        body = PAGE.format(lang=lang, title="Hallo" if lang == "de" else "Hello").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        return


class Served(unittest.TestCase):
    def setUp(self):
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Shop)
        self.origin = f"http://127.0.0.1:{self.server.server_port}"
        thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

    def test_a_page_gives_its_visible_text_language_and_links(self):
        seen = next_intl.request(self.origin, "/de", "de")
        self.assertEqual((seen.status, seen.lang), (200, "de"))
        self.assertEqual(seen.text, ["Shop", "Hallo", "Cart", "Away", "[alt] A tea & pot"])
        self.assertEqual(seen.links, ["/de/cart", "https://example.com/x"])
        self.assertEqual(seen.alternates, [("de", "/de")])

    def test_redirects_and_errors_are_answers_too(self):
        moved = next_intl.request(self.origin, "/old", "en")
        self.assertEqual((moved.status, moved.headers["location"]), (307, ["/en/cart"]))
        self.assertEqual(next_intl.request(self.origin, "/gone", "en").status, 404)

    def test_the_crawl_follows_links_inside_the_site_in_every_language(self):
        found = next_intl.crawl(self.origin, {"locales": ["en", "de"], "pages": ["/old"]})
        self.assertIn(("de", "/de/cart"), found)
        self.assertIn(("en", "/en/cart"), found)
        self.assertFalse([path for _, path in found if "example.com" in path])

    def test_a_project_without_addresses_per_language_is_asked_with_its_cookie(self):
        found = next_intl.crawl(self.origin, {"locales": ["en", "de"], "cookie": "lang", "depth": 0})
        self.assertEqual({key: seen.lang for key, seen in found.items()}, {("en", "/"): "en", ("de", "/"): "de"})


class Results(unittest.TestCase):
    def test_a_changed_text_is_reported_with_both_versions(self):
        old = next_intl.Seen(200, "en", ["Cart", "Add"])
        new = next_intl.Seen(200, "en", ["Cart", "Nav.add"])
        self.assertEqual(old.differences(new), ["text"])
        result = {
            "name": "shop",
            "pages": 1,
            "languages": 1,
            "texts": 2,
            "unsteady": 0,
            "different": 1,
            "other-differences": 0,
            "next-intl-removed": True,
            "changed": [{"locale": "en", "path": "/", "fields": {"text": [old.text, new.text]}}],
        }
        self.assertIn("text: `['Add']` became `['Nav.add']`", next_intl.report(result))

    def test_every_public_project_is_pinned_and_names_its_licence(self):
        projects = next_intl.tomllib.loads(next_intl.PROJECTS.read_text("utf-8"))["project"]
        public = {name: project for name, project in projects.items() if "repo" in project}
        self.assertGreaterEqual(len(public), 5)
        for name, project in public.items():
            with self.subTest(name):
                self.assertRegex(project["commit"], r"^[0-9a-f]{40}$")
                self.assertTrue(project["license"])
                self.assertGreater(len(project["locales"]), 1)
        self.assertTrue(json.dumps(list(public)))


if __name__ == "__main__":
    unittest.main()
