import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

import bench


class SizeTest(unittest.TestCase):
    def sizes(self, head, base):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "head").write_bytes(bytes(head))
            if base is None:
                return bench.size(root / "head", None).split()
            (root / "base").write_bytes(bytes(base))
            return bench.size(root / "head", root / "base").split()

    def test_growth_and_shrinking_are_named(self):
        self.assertEqual(
            self.sizes(1020, 1000), ["binary", "bytes", "1000", "1020", "+2.0%"]
        )
        self.assertEqual(
            self.sizes(900, 1000), ["binary", "bytes", "1000", "900", "-10.0%"]
        )

    def test_a_binary_without_a_base_is_listed_alone(self):
        self.assertEqual(
            self.sizes(1020, None), ["binary", "bytes", "not", "measured", "1020"]
        )


if __name__ == "__main__":
    unittest.main()
