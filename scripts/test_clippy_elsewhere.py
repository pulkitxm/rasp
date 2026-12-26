import importlib.util
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "clippy-elsewhere.py"
spec = importlib.util.spec_from_file_location("clippy_elsewhere", SCRIPT)
elsewhere = importlib.util.module_from_spec(spec)
spec.loader.exec_module(elsewhere)


class Compiler(unittest.TestCase):
    def test_the_output_is_found(self):
        for arguments, output in (
            (["-O0", "-c", "-o", "out/a.o", "a.c"], "out/a.o"),
            (["-nologo", "-Foout\\a.o", "-c", "a.c"], "out\\a.o"),
            (["/Fo", "a.o", "a.c"], "a.o"),
            (["-out:a.lib", "-nologo", "a.o"], "a.lib"),
            (["cq", "liba.a", "a.o"], "liba.a"),
            (["s", "liba.a"], "liba.a"),
            (["-E", "a.c"], None),
            (["--version"], None),
        ):
            self.assertEqual(elsewhere.output_of(arguments), output, arguments)

    def test_every_tool_writes_an_empty_object(self):
        for target, empty in elsewhere.TARGETS.items():
            with tempfile.TemporaryDirectory() as folder:
                found = elsewhere.tools(Path(folder), target)
                self.assertIn("CC_" + target.replace("-", "_"), found)
                for tool in found.values():
                    out = Path(folder, "new", "a.o")
                    subprocess.run(
                        [tool, "-c", "a.c", "-o", str(out)], check=True, env=os.environ
                    )
                    self.assertEqual(out.read_bytes(), empty)

    def test_an_archive_is_empty(self):
        with tempfile.TemporaryDirectory() as folder:
            for name in "a.lib", "liba.a":
                out = Path(folder, name)
                elsewhere.compile_nothing("aarch64-apple-darwin", ["cq", str(out)])
                self.assertEqual(out.read_bytes(), b"!<arch>\n")


if __name__ == "__main__":
    unittest.main()
