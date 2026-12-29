import hashlib
import io
import os
import shutil
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "kotlin-sources.sh"
FIRST = "https://repo1.maven.org/maven2"
SECOND = "https://maven-central.storage-download.googleapis.com/maven2"
JAR = "org/a/b/1/b-1-sources.jar"
CURL = """#!/usr/bin/env bash
set -eu
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out=$2; shift ;;
    https://*) url=$1 ;;
  esac
  shift
done
echo "$url" >>"$FAKE/asked"
if grep -qxF "$(wc -l <"$FAKE/asked" | tr -d ' ')" "$FAKE/refused"; then
  echo "curl: (22) The requested URL returned error: 429" >&2
  exit 22
fi
cp "$FAKE/jar" "$out"
"""


def jar(text):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as archive:
        archive.writestr("a/B.kt", text)
    return data.getvalue()


class KotlinSources(unittest.TestCase):
    def fetch(self, refused, given="class B\n"):
        with tempfile.TemporaryDirectory() as top:
            top = Path(top)
            for folder in ("scripts", "bin", "crates/rasp-kotlin/tests"):
                (top / folder).mkdir(parents=True)
            shutil.copy(SCRIPT, top / "scripts")
            digest = hashlib.sha256(jar("class B\n")).hexdigest()
            (top / "crates/rasp-kotlin/tests/sources.txt").write_text(
                f"{digest}  {FIRST}/{JAR}\n"
            )
            (top / "jar").write_bytes(jar(given))
            (top / "asked").touch()
            (top / "refused").write_text("".join(f"{count}\n" for count in refused))
            for name, text in (("curl", CURL), ("sleep", "#!/bin/sh\n")):
                (top / "bin" / name).write_text(text)
                (top / "bin" / name).chmod(0o755)
            path = f"{top / 'bin'}{os.pathsep}{os.environ['PATH']}"
            ran = subprocess.run(
                ["bash", str(top / "scripts/kotlin-sources.sh"), str(top / "out")],
                env={**os.environ, "PATH": path, "FAKE": str(top)},
                capture_output=True,
                check=False,
            )
            source = top / "out/b-1/a/B.kt"
            return (
                ran.returncode,
                (top / "asked").read_text().split(),
                source.read_text() if source.exists() else None,
            )

    def test_the_first_server_is_enough(self):
        self.assertEqual(self.fetch([]), (0, [f"{FIRST}/{JAR}"], "class B\n"))

    def test_the_mirror_is_asked_when_a_server_refuses(self):
        both = [f"{FIRST}/{JAR}", f"{SECOND}/{JAR}"]
        self.assertEqual(self.fetch([1]), (0, both, "class B\n"))
        self.assertEqual(self.fetch([1, 2, 3]), (0, both * 2, "class B\n"))

    def test_it_fails_when_no_server_answers(self):
        both = [f"{FIRST}/{JAR}", f"{SECOND}/{JAR}"]
        code, asked, source = self.fetch(range(1, 7))
        self.assertNotEqual(code, 0)
        self.assertEqual((asked, source), (both * 3, None))

    def test_another_text_is_refused(self):
        for refused in ([], [1]):
            code, _, source = self.fetch(refused, "class C\n")
            self.assertNotEqual(code, 0)
            self.assertIsNone(source)


if __name__ == "__main__":
    unittest.main()
