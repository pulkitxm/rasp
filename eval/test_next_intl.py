import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import next_intl
import next_intl_unknown

PAGE = """<!doctype html><html lang="{lang}" dir="ltr"><head><title>Shop</title>
<meta name="description" content="Tea &amp; cups"/><link rel="canonical" href="/{lang}"/>
<link rel="alternate" hreflang="de" href="/de"/><script src="/app.js"></script><script>var hidden = 1;</script></head>
<body><h1>{title}<!-- -->, you</h1><svg><title>Cup</title></svg><a href="/{lang}/cart">Cart</a> <a href="https://example.com/x">Away</a>
<img alt="A  tea &amp; pot" src="/tea.png"></body></html>"""


class Shop(BaseHTTPRequestHandler):
    def do_GET(self):
        lang = (
            "de"
            if self.path.startswith("/de")
            or "lang=de" in (self.headers.get("Cookie") or "")
            else "en"
        )
        if self.path == "/old":
            self.send_response(307)
            self.send_header("Location", "/en/cart")
            self.end_headers()
            return
        if self.path.startswith("/xx"):
            self.send_response(307)
            self.send_header("Location", f"/en{self.path}")
            self.end_headers()
            return
        if self.path.endswith(("/gone", "/no-such-page")) or self.path.startswith(
            ("/x.x", "/en/xx", "/sitemap-", "/favicon-")
        ):
            self.send_response(404)
            self.end_headers()
            return
        body = PAGE.format(
            lang=lang, title="Hallo" if lang == "de" else "Hello"
        ).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header(
            "Link",
            f"</{lang}.woff2>; rel=preload; as=font, <{self.path}>; rel=alternate; hreflang={lang}",
        )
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
        self.assertEqual((seen.status, seen.lang, seen.dir), (200, "de", "ltr"))
        self.assertEqual(
            (seen.title, seen.description, seen.canonical),
            ("Shop", "Tea & cups", "/de"),
        )
        self.assertEqual(seen.text, ["Hallo, you", "Cart Away", "[alt] A tea & pot"])
        self.assertEqual(seen.links, ["/de/cart", "https://example.com/x"])
        self.assertEqual(seen.alternates, ["de /de"])
        self.assertEqual(seen.scripts, ["/app.js"])
        self.assertEqual(seen.headers, ["link: </de>; rel=alternate; hreflang=de"])

    def test_redirects_and_errors_are_answers_too(self):
        moved = next_intl.request(self.origin, "/old", "en")
        self.assertEqual((moved.status, moved.location), (307, "/en/cart"))
        self.assertEqual(next_intl.request(self.origin, "/gone", "en").status, 404)

    def test_the_crawl_follows_links_inside_the_site_in_every_language(self):
        found, left = next_intl.crawl(
            self.origin, {"locales": ["en", "de"], "pages": ["/old"]}
        )
        self.assertEqual(left, 0)
        self.assertIn(("de", "/de/cart"), found)
        self.assertIn(("en", "/en/cart"), found)
        self.assertFalse([path for _, path in found if "example.com" in path])

    def test_a_project_without_addresses_per_language_is_asked_with_its_cookie(self):
        found, _ = next_intl.crawl(
            self.origin, {"locales": ["en", "de"], "cookie": "lang"}
        )
        self.assertEqual((found["en", "/"].lang, found["de", "/"].lang), ("en", "de"))

    def test_a_project_below_a_base_path_is_asked_there(self):
        project = {"locales": ["en", "de"], "base": "/shop"}
        self.assertEqual(
            next_intl.starts_of(self.origin, project, "de")[:3],
            ["/shop", "/shop/de", "/shop/de/no-such-page"],
        )
        self.assertEqual(next_intl.language_of("/shop/de/cart?x=1", project), "de")
        self.assertIsNone(next_intl.language_of("/shop/design", project))

    def test_unknown_languages_are_asked_past_the_proxy_too_and_redirects_are_followed(
        self,
    ):
        project = {"locales": ["en"]}
        pages, _ = next_intl.crawl(self.origin, project)
        found = next_intl.ask_strange(self.origin, project, pages)
        self.assertEqual(
            {path: (seen.status, seen.location) for (_, path), seen in found.items()},
            {
                "/xx": (307, "/en/xx"),
                "/en/xx": (404, None),
                "/xx/cart": (307, "/en/xx/cart"),
                "/en/xx/cart": (404, None),
                "/xx.html": (307, "/en/xx.html"),
                "/en/xx.html": (404, None),
                "/sitemap-xx.xml": (404, None),
                "/favicon-xx.png": (404, None),
                "/x.x/cart": (404, None),
                "/en/cart/no-such-page": (404, None),
            },
        )
        self.assertFalse(found.keys() & pages.keys())
        self.assertEqual(
            next_intl.ask_strange(self.origin, {**project, "cookie": "lang"}, pages), {}
        )

    def test_the_deeper_page_of_a_language_has_no_language_and_no_base_in_it(self):
        page = seen(scripts=["/app.js"])
        pages = {
            ("en", "/shop/en"): page,
            ("en", "/shop/en/gone"): seen(status=404),
            ("en", "/shop/en/cart?a=1"): page,
        }
        project = {"locales": ["en", "de"], "base": "/shop"}
        self.assertEqual(
            next_intl.deeper_page(pages, project, "en"), ("/shop/en/cart", "/cart")
        )
        self.assertEqual(
            list(next_intl.strange_addresses(pages, project, "en")),
            [
                "/shop/xx", "/shop/xx.html", "/shop/sitemap-xx.xml", "/shop/favicon-xx.png",
                "/shop/xx/cart", "/shop/x.x/cart", "/shop/en/cart/no-such-page",
            ],
        )  # fmt: skip
        self.assertEqual(
            list(next_intl.strange_addresses(pages, project, "de"))[-3:],
            ["/shop/xx/about", "/shop/x.x/about", "/shop/de/about/no-such-page"],
        )

    def test_a_redirect_is_followed_inside_the_site_only(self):
        self.assertEqual(
            next_intl.next_step(
                seen(status=307, location="/en/xx.html?a=1"), "/xx.html"
            ),
            "/en/xx.html?a=1",
        )
        self.assertIsNone(
            next_intl.next_step(
                seen(status=307, location="https://example.com/en"), "/xx"
            )
        )
        self.assertIsNone(next_intl.next_step(seen(status=404), "/xx"))

    def test_each_change_of_a_status_is_named(self):
        changed = [
            {"locale": "en", "path": path, "fields": {"status": status}}
            for path, status in (
                ("/a.b", [404, 200]),
                ("/c.d", [500, 404]),
                ("/e.f", [500, 404]),
            )
        ]
        result = finished(changed=changed, groups=next_intl.grouped(changed))
        self.assertEqual(
            next_intl.why(result, []),
            "2 addresses such as /c.d answered 500 and now 404; 1 address such as /a.b answered 404 and now 200",
        )

    def test_another_text_with_the_same_status_is_named_by_its_field(self):
        changed = [
            {
                "locale": "en",
                "path": "/cart",
                "fields": {"text": [["Cart"], ["Basket"]]},
            }
        ]
        result = finished(changed=changed, groups=next_intl.grouped(changed))
        self.assertEqual(
            next_intl.why(result, []), "1 address such as /cart with another text"
        )

    def test_a_crawl_that_stops_early_says_how_many_pages_are_missing(self):
        found, left = next_intl.crawl(self.origin, {"locales": ["en"], "most-pages": 2})
        self.assertEqual(len(found), 2)
        self.assertGreater(left, 0)


class Driver(BaseHTTPRequestHandler):
    asked = []
    texts = []

    def answer(self):
        size = int(self.headers.get("Content-Length") or 0)
        body = json.loads(self.rfile.read(size) or b"null")
        self.asked.append((self.command, self.path, body))
        value = None
        if self.path == "/session":
            value = {"sessionId": "s1"}
        elif self.path.endswith("/execute/sync"):
            text = self.texts.pop(0) if len(self.texts) > 1 else self.texts[0]
            value = ["Shop", "de", "ltr", text, "complete"]
        elif self.path.endswith("/se/log"):
            value = [
                {
                    "level": "SEVERE",
                    "source": "javascript",
                    "message": "http://a/_next/x.js 1:20 Error #418",
                },
                {
                    "level": "SEVERE",
                    "source": "network",
                    "message": "http://a/tea.png - Failed to load",
                },
                {"level": "INFO", "source": "console-api", "message": "hello"},
            ]
        is_away = self.path.endswith("/url") and body["url"].endswith("/away")
        if is_away:
            value = {
                "message": "unknown error: net::ERR_NAME_NOT_RESOLVED\n  (Session info: chrome)"
            }
        data = json.dumps({"value": value}).encode()
        self.send_response(500 if is_away else 200)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = do_DELETE = answer

    def log_message(self, *_):
        return


class InABrowser(unittest.TestCase):
    def test_a_page_is_read_when_its_text_stands_still_and_names_its_errors(self):
        Driver.asked, Driver.texts = [], ["Loading", "Hallo\n\n  Korb "]
        server = ThreadingHTTPServer(("127.0.0.1", 0), Driver)
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        address = f"http://127.0.0.1:{server.server_port}"
        with next_intl.browser.opened(address, "http://a", "de", "lang") as tab:
            shown = tab.look("http://a", "/de")
            missing = tab.look("http://a", "/away")
        self.assertEqual(
            missing, {"not opened": "unknown error: net::ERR_NAME_NOT_RESOLVED"}
        )
        self.assertEqual(shown["shown text"], ["Hallo", "Korb"])
        self.assertEqual(
            (shown["shown lang"], shown["browser errors"]), ("de", ["Error #418"])
        )
        cookies = [
            body["cookie"] for _, path, body in Driver.asked if path.endswith("/cookie")
        ]
        self.assertEqual(cookies, [{"name": "lang", "value": "de", "path": "/"}])
        self.assertEqual(Driver.asked[-1][:2], ("DELETE", "/session/s1"))


def seen(**values):
    return next_intl.Seen(**{"status": 200, "lang": "en", **values})


def finished(**values):
    return {
        "name": "shop", "locales": ["en"], "stage": "compared", "pages": 1, "addresses": 4, "in a browser": 1, "texts": 2,
        "equal": 0, "equal addresses": 4, "noise": [], "not fetched": 0, "next-intl removed": True, "javascript": [9000, 7000],
        "html": [90, 80], "left": [], "by hand": [], "refused": False, "repo": "acme/shop", "commit": "abc", "folder": None,
        "kind": "shop", "groups": [], "changed": [], **values,
    }  # fmt: skip


@unittest.skipIf(os.name == "nt", "the stand-in for rasp is a shell script")
class Moves(unittest.TestCase):
    def moved(self, script):
        with tempfile.TemporaryDirectory() as folder:
            work = Path(folder)
            code, rasp = work / "code", work / "rasp"
            code.mkdir()
            (code / "a.ts").write_text("old", "utf-8")
            subprocess.run(["git", "init", "-q"], cwd=code, check=True)
            rasp.write_text(f"#!/bin/sh\n{script}\n", "utf-8")
            rasp.chmod(0o755)
            said, is_refused = next_intl.migrate(str(rasp), code, code, work)
            return said, is_refused, (code / "a.ts").read_text("utf-8")

    def test_a_move_that_is_refused_is_done_with_force_and_marked(self):
        said, is_refused, text = self.moved(
            '[ "$4" = --force ] || exit 1; printf new > a.ts; echo moved'
        )
        self.assertEqual((said, is_refused, text), ("moved\n", True, "new"))

    def test_a_move_that_is_refused_with_force_too_is_a_refusal(self):
        with self.assertRaises(next_intl.Refused):
            self.moved("echo nothing; exit 1")

    def test_the_answers_from_before_the_move_are_read_again_as_they_were(self):
        with tempfile.TemporaryDirectory() as folder:
            pages = {
                ("de", "/de"): seen(
                    text=["Hallo"], shown={"shown title": "Korb"}, scripts=12
                )
            }
            kept = next_intl.kept_pages(Path(folder) / "before.json", [pages, {}])
            self.assertEqual(kept, [pages, {}])
            self.assertEqual(next_intl.kept_pages(Path(folder) / "before.json"), kept)

    def test_a_service_of_a_project_is_answered_from_the_list(self):
        project = {
            "answer": '[{"id": "1"}]',
            "env": {"SERVICE": "{service}/v1", "MODE": "plain"},
        }
        with next_intl.answering(project) as answered:
            self.assertEqual(answered["env"]["MODE"], "plain")
            with next_intl.urllib.request.urlopen(answered["env"]["SERVICE"]) as reply:
                self.assertEqual(json.loads(reply.read()), [{"id": "1"}])
        with next_intl.answering({"env": {}}) as answered:
            self.assertEqual(answered, {"env": {}})

    def test_the_package_is_put_aside_and_back_for_the_next_run(self):
        with tempfile.TemporaryDirectory() as folder:
            top, aside = Path(folder) / "top", Path(folder) / "aside"
            app = top / "apps/web"
            held = [top / "node_modules/next-intl", app / "node_modules/use-intl"]
            for path in held:
                path.mkdir(parents=True)
            next_intl.without_package(app, top, aside)
            self.assertFalse(any(path.exists() for path in held))
            next_intl.with_package(app, top, aside)
            self.assertTrue(all(path.exists() for path in held))

    def test_every_small_app_still_fits_the_example_app(self):
        for name in next_intl_unknown.FORMS:
            with self.subTest(name), tempfile.TemporaryDirectory() as folder:
                place = Path(folder) / "code"
                next_intl_unknown.write(name, place)
                next_intl_unknown.write(name, place)
                layout = (place / next_intl_unknown.LAYOUT).read_text("utf-8")
                self.assertEqual(
                    "notFound()" in layout, name in next_intl_unknown.CHECKED_BY_LAYOUT
                )

    def test_a_refusal_that_changes_files_is_a_failure(self):
        with self.assertRaises(next_intl.Failed):
            self.moved("printf broken > a.ts; exit 1")


class Results(unittest.TestCase):
    def test_no_difference_in_a_link_is_explained(self):
        reasons = next_intl.tomllib.loads(next_intl.PROJECTS.read_text("utf-8"))[
            "reason"
        ]
        for before, after in (
            ("/pl", "/"),
            ("/pl/faq", "/faq"),
            ("/en", "/"),
            ("/pl/faq", "/"),
        ):
            group = {
                "field": "links",
                "before": [before],
                "after": [after],
                "locale": "pl",
            }
            with self.subTest(before):
                self.assertIsNone(next_intl.reason_of(group, reasons, "shop"))

    def test_only_a_page_that_failed_may_become_one_that_is_not_found(self):
        reasons = next_intl.tomllib.loads(next_intl.PROJECTS.read_text("utf-8"))[
            "reason"
        ]
        for before, after, is_explained in (
            (500, 404, True),
            (404, 500, False),
            (200, 404, False),
            (404, 200, False),
        ):
            group = {
                "field": "status",
                "before": before,
                "after": after,
                "locale": "pl",
            }
            with self.subTest(before=before, after=after):
                self.assertEqual(
                    bool(next_intl.reason_of(group, reasons, "shop")), is_explained
                )

    def test_a_changed_text_is_reported_with_both_versions(self):
        old, new = seen(text=["Cart", "Add"]), seen(text=["Cart", "Nav.add"])
        fields = next_intl.changes(old, old, new)
        self.assertEqual(fields, {"text": [["Cart", "Add"], ["Cart", "Nav.add"]]})
        groups = next_intl.grouped([{"locale": "en", "path": "/", "fields": fields}])
        result = finished(groups=groups)
        self.assertIn("`['Add']` became `['Nav.add']`", next_intl.report(result))
        self.assertFalse(next_intl.is_good(result, []))

    def test_only_the_lines_that_change_by_themselves_are_ignored(self):
        old, control = (
            seen(text=["Now 10:01", "Cart"]),
            seen(text=["Now 10:02", "Cart"]),
        )
        self.assertEqual(
            next_intl.changes(old, control, seen(text=["Now 10:03", "Cart"])), {}
        )
        self.assertEqual(
            list(next_intl.changes(old, control, seen(text=["Now 10:03", "Basket"]))),
            ["text"],
        )
        self.assertEqual(
            list(
                next_intl.changes(
                    old, control, seen(text=["Now 10:03", "More", "Cart"])
                )
            ),
            ["text"],
        )
        self.assertEqual(next_intl.noise(old, control), ["text"])

    def test_a_difference_with_a_named_reason_is_explained_and_no_other(self):
        reason = {
            "fields": ["links"],
            "change": r'en: \["/en"\] -> \["/"\]',
            "why": "shorter",
        }
        groups = [
            {
                "field": "links",
                "before": ["/en"],
                "after": ["/"],
                "pages": 1,
                "example": "/",
                "locale": "en",
            }
        ]
        self.assertTrue(next_intl.is_good(finished(groups=groups), [reason]))
        self.assertEqual(
            next_intl.outcome(finished(groups=groups), [reason]), "explained"
        )
        self.assertEqual(next_intl.outcome(finished(groups=groups), []), "different")
        self.assertFalse(
            next_intl.is_good(
                finished(groups=groups), [{**reason, "projects": ["other"]}]
            )
        )
        groups[0]["field"] = "text"
        self.assertFalse(next_intl.is_good(finished(groups=groups), [reason]))

    def test_the_table_never_counts_a_project_that_did_not_build(self):
        broken = finished(
            name="broken", stage="build before", error="`next build` ended with 1\nmore"
        )
        stuck = finished(
            name="stuck", stage="build after", error="`next build` ended with 1"
        )
        with tempfile.TemporaryDirectory() as folder:
            for result in (finished(equal=1), broken, stuck):
                place = Path(folder) / result["name"]
                place.mkdir()
                (place / "result.json").write_text(json.dumps(result), "utf-8")
            table = next_intl.table(Path(folder), [], "rasp 1", "abc")
        self.assertEqual([each["name"] for each in table["unusable"]], ["broken"])
        self.assertEqual(
            [(each["name"], each["result"]) for each in table["projects"]],
            [("shop", "equal"), ("stuck", "build after")],
        )
        self.assertEqual(
            table["projects"][0]["javascript"], {"before": 9000, "after": 7000}
        )
        self.assertFalse(next_intl.is_good(stuck, []))

    def test_a_refused_move_stays_refused_when_the_rest_is_the_same_with_force(self):
        self.assertEqual(next_intl.outcome(finished(refused=True), []), "refused")

    def test_a_refused_move_is_named_and_is_no_failure(self):
        stuck = finished(
            stage="build after",
            refused=True,
            error="no",
            **{"to do": ["a.ts:1 x", "b.ts:2 y"]},
        )
        self.assertEqual(next_intl.outcome(stuck, []), "refused")
        self.assertTrue(next_intl.is_good(stuck, []))
        self.assertEqual(
            next_intl.why(stuck, []),
            "2 things to do by hand, so nothing is written without --force; the rest alone does not build",
        )

    def test_both_lists_of_a_move_are_read(self):
        said = (
            "+  code\nto do by hand, because it cannot be moved:\n  a.ts:1 x\ndifferent after the move:\n  b.ts:2 y\n"
            "wrote the typed texts\n  c.ts\n"
        )
        self.assertEqual(next_intl.left_over(said), ["a.ts:1 x", "b.ts:2 y"])
        self.assertEqual(next_intl.left_over(said, next_intl.LISTS[:1]), ["a.ts:1 x"])

    def test_the_site_counts_only_what_is_to_do_by_hand_and_names_a_real_difference(
        self,
    ):
        changed = [
            {
                "locale": "en",
                "path": "/map",
                "fields": {"status": [404, 200], "title": [None, "Shop"]},
            }
        ]
        said = "to do by hand, because it cannot be moved:\n  a.ts:1 x\ndifferent after the move:\n  b.ts:2 y\n"
        with tempfile.TemporaryDirectory() as folder:
            result = finished(
                refused=True, groups=next_intl.grouped(changed), changed=changed
            )
            (Path(folder) / "result.json").write_text(json.dumps(result), "utf-8")
            (Path(folder) / "migrate.txt").write_text(said, "utf-8")
            (entry,) = next_intl.site(Path(folder), [], [], 7)
        self.assertEqual(entry["result"], "refused")
        self.assertEqual(
            entry["why"],
            "1 thing to do by hand, so nothing is written without --force; "
            "1 address such as /map answered 404 and now 200; "
            "rasp i18n migrate names 1 thing that is different after the move",
        )

    def test_a_page_the_browser_cannot_open_before_the_move_is_compared_without_it(
        self,
    ):
        lost = {"not opened": "net::ERR_NAME_NOT_RESOLVED"}
        old, control = (
            seen(text=["Sign in"], shown={"shown text": ["Sign in"]}),
            seen(text=["Sign in"], shown=lost),
        )
        self.assertEqual(
            next_intl.changes(old, control, seen(text=["Sign in"], shown=lost)), {}
        )
        self.assertEqual(
            list(next_intl.changes(old, control, seen(text=["Login"], shown=lost))),
            ["text"],
        )
        self.assertEqual(
            list(next_intl.changes(old, old, seen(text=["Sign in"], shown=lost))),
            ["shown text"],
        )

    def test_a_link_header_is_only_explained_on_a_redirect(self):
        reasons = next_intl.tomllib.loads(next_intl.PROJECTS.read_text("utf-8"))[
            "reason"
        ]
        for name, is_explained in (("link on a redirect", True), ("link", False)):
            before = [
                f'{name}: </en>; rel="alternate"',
                "set-cookie: NEXT_LOCALE=en; Path=/",
            ]
            group = {"field": "headers", "before": before, "after": [], "locale": "en"}
            with self.subTest(name):
                self.assertEqual(
                    bool(next_intl.reason_of(group, reasons, "resume-builder")),
                    is_explained,
                )

    def test_the_site_gets_every_public_project_and_sizes_only_when_both_are_known(
        self,
    ):
        stuck = finished(repo="acme/stuck", stage="build after", error="no")
        with tempfile.TemporaryDirectory() as folder:
            for name, result in (
                ("a", finished(equal=1)),
                ("b", stuck),
                ("c", finished(repo=None)),
            ):
                (Path(folder) / name).mkdir()
                (Path(folder) / name / "result.json").write_text(
                    json.dumps(result), "utf-8"
                )
            first, second = next_intl.site(Path(folder), [], [], 7)
        self.assertEqual(
            (first["project"], first["equal"], first["why"]), ("acme/shop", 1, "")
        )
        self.assertEqual(first["scripts"], {"before": 9, "after": 7})
        self.assertEqual(first["browser"], 1)
        self.assertEqual(
            (first["run"], first["result"], second["result"]),
            (7, "equal", "build after"),
        )
        self.assertEqual(
            (second["project"], second["why"]),
            ("acme/stuck", "stopped at: build after"),
        )
        self.assertNotIn("scripts", second)

    def test_a_lost_404_is_a_difference_but_no_page(self):
        lost = next_intl.changed_pages(
            {("en", "/x.x"): seen(status=404)},
            {("en", "/x.x"): seen(status=404)},
            {("en", "/x.x"): seen()},
        )
        result = finished(
            **{
                "equal": 1,
                "equal addresses": 3,
                "changed": lost,
                "groups": next_intl.grouped(lost),
            }
        )
        self.assertEqual(next_intl.outcome(result, []), "different")
        line = next_intl.row(result, [])
        self.assertEqual(
            (line["pages"], line["equal"], line["addresses"], line["equalAddresses"]),
            (1, 1, 4, 3),
        )

    def test_the_site_gives_the_reason_of_a_refusal_only_when_migrate_names_it(self):
        refusals = [
            {
                "project": "shop",
                "line": "the Pages Router",
                "why": "It uses the Pages Router.",
            }
        ]
        stuck = finished(
            stage="build after",
            refused=True,
            error="no",
            **{"to do": ["a.tsx:1 the Pages Router is not supported"]},
        )
        self.assertEqual(
            next_intl.refusal(stuck, refusals), "It uses the Pages Router."
        )
        self.assertIsNone(
            next_intl.refusal({**stuck, "to do": ["a.tsx:1 x"]}, refusals)
        )
        self.assertEqual(
            next_intl.refusal({**stuck, "stage": "compared"}, refusals),
            "It uses the Pages Router.",
        )
        self.assertIsNone(next_intl.refusal({**stuck, "refused": False}, refusals))

    def test_a_refused_project_says_when_every_page_is_the_same_with_force(self):
        same = finished(refused=True)
        self.assertEqual(
            next_intl.with_force(same, "No."),
            "No. With --force every page is the same.",
        )
        self.assertEqual(next_intl.with_force({**same, "refused": False}, ""), "")
        self.assertEqual(
            next_intl.with_force({**same, "stage": "build after"}, "No."), "No."
        )
        self.assertEqual(next_intl.with_force({**same, "groups": [{}]}, "No."), "No.")

    def test_every_refusal_names_a_project_of_the_list(self):
        listed = next_intl.tomllib.loads(next_intl.PROJECTS.read_text("utf-8"))
        self.assertLessEqual(
            {each["project"] for each in listed["refusal"]}, listed["project"].keys()
        )

    def test_the_table_counts_a_page_once_for_each_reason(self):
        fields = {"text": [["Cart", "Add", "Pay"], ["Basket", "Add", "Buy"]]}
        changed = [
            {"locale": "en", "path": path, "fields": fields} for path in ("/", "/cart")
        ]
        result = finished(groups=next_intl.grouped(changed), changed=changed)
        different = next_intl.row(result, [])["different"]
        self.assertEqual(
            [(each["field"], each["pages"], each["why"]) for each in different],
            [("text", 2, "not explained")],
        )

    def test_every_public_project_is_pinned_and_names_its_licence(self):
        projects = next_intl.tomllib.loads(next_intl.PROJECTS.read_text("utf-8"))[
            "project"
        ]
        public = {
            name: project for name, project in projects.items() if "repo" in project
        }
        self.assertGreaterEqual(len(public), 12)
        for name, project in public.items():
            with self.subTest(name):
                self.assertRegex(project["commit"], r"^[0-9a-f]{40}$")
                self.assertIn(
                    project["license"], ("MIT", "Apache-2.0", "BSD-3-Clause", "ISC")
                )
                self.assertTrue(project["kind"])
                self.assertGreaterEqual(len(project["locales"]), 1)
        self.assertTrue(json.dumps(list(public)))


if __name__ == "__main__":
    unittest.main()
