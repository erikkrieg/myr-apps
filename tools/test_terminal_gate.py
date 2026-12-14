"""Check the terminal command line without opening a terminal."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest

from terminal_gate import ROOT, arguments


class TerminalGate(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.folder = Path(directory.name)
        self.binary = self.folder / "sample"
        self.binary.write_bytes(b"abc")
        self.binary.chmod(0o700)
        self.options = ["--binary-dir", str(self.folder)]

    def test_default_is_synthetic_and_reports_binary_digest(self):
        with contextlib.redirect_stderr(io.StringIO()) as log:
            args = arguments("sample", live=True, argv=self.options)
        self.assertIsNone(args.capture)
        self.assertFalse(args.live)
        self.assertEqual(args.binaries, {"sample": self.binary.resolve()})
        self.assertIn(str(self.binary.resolve()), log.getvalue())
        self.assertIn("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", log.getvalue())

    def test_rejects_implicit_missing_or_non_executable_binary(self):
        self.binary.chmod(0o600)
        for name, argv in [("sample", []), ("missing", self.options), ("sample", self.options)]:
            with self.subTest(name=name, argv=argv), contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                arguments(name, argv=argv)

    def test_capture_requires_an_empty_external_directory_and_synthetic_mode(self):
        output = self.folder / "captures"
        alias = self.folder / "checkout"
        alias.symlink_to(ROOT, target_is_directory=True)
        with contextlib.redirect_stderr(io.StringIO()):
            args = arguments("sample", argv=[*self.options, "--capture", str(output)])
            self.assertEqual(args.capture, output.resolve())
            self.assertFalse(output.exists())
            for flags in [["--capture", str(alias / "images")], ["--capture", str(self.folder)],
                          ["--live", "--capture", str(output)]]:
                with self.subTest(flags=flags), self.assertRaises(SystemExit):
                    arguments("sample", live=True, argv=[*self.options, *flags])
