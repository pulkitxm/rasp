import unittest

from orders.pricing import total


class Total(unittest.TestCase):
    def test_adds_the_lines_up(self):
        self.assertEqual(total([{"cents": 450, "count": 2}]), 900)
