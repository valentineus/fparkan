"""Small counterexamples for the FParkan reachability audit. No GOG files required."""

import unittest
from unittest.mock import patch

import reachability as audit


class Reachability(unittest.TestCase):
    def setUp(self):
        self.pe = audit.Image(bytearray(256), 0x10000000, (16, 160), set(), {180}, [], set(), 0, "")
        self.pe.data[59:67] = b"\xc3\x90\x90\x90\x90\x31\xc0\xc3"
        self.sites = {59: (1, "RET", None), 64: (2, "XOR", 66), 66: (1, "RET", None)}

    def classify(self, *edges):
        ledger = {64: (3, "engine", "none", "example")}
        flow = ({64: [(64, 67)]}, self.sites, edges, 0)
        with patch.object(audit, "read_flow", return_value=flow):
            rows, _ = audit.inspect(None, "sample", ledger, self.pe, {64}, [])
            return rows[0][3]

    def test_internal_branch_is_not_an_external_root(self):
        self.assertEqual(self.classify(("40", "42", "flow")), "raw-clear")
        self.assertEqual(self.classify(("10", "42", "flow")), "review")
        self.assertEqual(self.classify(("10", "3f", "flow")), "review")
        self.assertEqual(self.classify(("-", "41", "root")), "review")
        self.pe.roots.add(65)
        self.assertEqual(self.classify(), "review")

    def test_fallthrough_and_relocation(self):
        self.sites[59] = (1, "NOP", 60)
        self.assertEqual(self.classify(), "review")
        self.sites[59] = (1, "RET", None)
        self.pe.data[180:184] = (self.pe.base + 66).to_bytes(4, "little")
        self.assertEqual(self.classify(), "review")

    def test_relative_branches(self):
        for code in (b"\xeb\x20", b"\xe8\x1d\0\0\0", b"\x0f\x85\x1c\0\0\0", b"\x66\xe9\x1e\0"):
            with self.subTest(code=code):
                self.pe.data[32:38] = code.ljust(6, b"\0")
                self.assertEqual(self.classify(), "review")

    def test_relative_displacement_is_not_a_literal_pointer(self):
        self.sites[32] = (5, "CALL", 37)
        self.pe.data[32:37] = b"\xe8\x42\0\0\0"
        self.assertEqual(self.classify(), "decoded")
        self.sites[32] = (5, "PUSH", 37)
        self.pe.data[32] = 0x68
        self.assertEqual(self.classify(), "review")

    def test_invalid_body_cannot_appear_isolated(self):
        self.sites[64] = (1, "NOP", 65)
        with self.assertRaises(ValueError):
            self.classify()


if __name__ == "__main__":
    unittest.main()
