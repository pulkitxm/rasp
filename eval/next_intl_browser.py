import json
import os
import re
import shutil
import socket
import subprocess
import time
import urllib.error
import urllib.request
from contextlib import contextmanager
from pathlib import Path

LOOK = """return [document.title, document.documentElement.lang, document.documentElement.dir,
document.body ? document.body.innerText : "", document.readyState]"""
SETTLED = 0.4
PATIENCE = 10


def lines_of(text):
    lines = re.sub(r"[ \t\r\f\v\u00a0]+", " ", text).split("\n")
    return [line.strip() for line in lines if line.strip()]


def driver():
    folder = os.environ.get("CHROMEWEBDRIVER")
    return (
        str(Path(folder) / "chromedriver") if folder else shutil.which("chromedriver")
    )


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def error_text(message, origin):
    text = re.sub(r"^\S+ \d+:\d+ ", "", message.replace(origin, ""))
    return re.sub(r"\S*/_next/\S+", "", text).strip()[:300]


class Tab:
    def __init__(self, address):
        self.address = address

    def ask(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        asked = urllib.request.Request(
            self.address + path,
            data,
            {"Content-Type": "application/json"},
            method=method,
        )
        with urllib.request.urlopen(asked, timeout=60) as answer:
            return json.loads(answer.read())["value"]

    def errors(self, origin):
        found = self.ask("POST", "/se/log", {"type": "browser"})
        severe = [
            each["message"]
            for each in found
            if each["level"] == "SEVERE" and each.get("source") != "network"
        ]
        return sorted({error_text(message, origin) for message in severe})

    def look(self, origin, path):
        try:
            self.ask("POST", "/url", {"url": origin + path})
        except urllib.error.HTTPError as error:
            with error:
                message = json.loads(error.read())["value"]["message"]
            return {"not opened": message.splitlines()[0].replace(origin, "")}
        started = time.monotonic()
        last, since = None, started
        while time.monotonic() - started < PATIENCE:
            now = self.ask("POST", "/execute/sync", {"script": LOOK, "args": []})
            if now != last:
                last, since = now, time.monotonic()
            elif now[4] == "complete" and time.monotonic() - since >= SETTLED:
                break
            time.sleep(0.1)
        title, lang, direction, text, _ = last
        return {
            "shown title": title,
            "shown lang": lang,
            "shown dir": direction,
            "shown text": lines_of(text),
            "browser errors": self.errors(origin),
        }


def options(locale):
    return {
        "capabilities": {
            "alwaysMatch": {
                "browserName": "chrome",
                "pageLoadStrategy": "eager",
                "goog:loggingPrefs": {"browser": "ALL"},
                "goog:chromeOptions": {
                    "args": [
                        "--headless=new",
                        "--no-sandbox",
                        "--window-size=1440,1000",
                        "--force-prefers-reduced-motion",
                        "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE localhost",
                    ],
                    "prefs": {"intl.accept_languages": locale},
                },
            }
        }
    }


@contextmanager
def opened(address, origin, locale, cookie=None):
    base = Tab(address)
    session = base.ask("POST", "/session", options(locale))
    tab = Tab(f"{address}/session/{session['sessionId']}")
    try:
        if cookie:
            tab.ask("POST", "/url", {"url": f"{origin}/robots.txt"})
            tab.ask(
                "POST",
                "/cookie",
                {"cookie": {"name": cookie, "value": locale, "path": "/"}},
            )
        yield tab
    finally:
        tab.ask("DELETE", "")


@contextmanager
def chrome(log):
    port = free_port()
    with log.open("ab") as out:
        server = subprocess.Popen([driver(), f"--port={port}"], stdout=out, stderr=out)
    address = f"http://127.0.0.1:{port}"
    try:
        for _ in range(100):
            try:
                if Tab(address).ask("GET", "/status")["ready"]:
                    break
            except (urllib.error.URLError, ConnectionError):
                time.sleep(0.1)
        else:
            raise TimeoutError("chromedriver did not start in 10 seconds")
        yield address
    finally:
        server.terminate()
        server.wait(timeout=30)
