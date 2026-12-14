"""Check the measurement observer without app binaries, clocks or real process samples."""
import codecs
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import measure_terminal as measure


class TerminalMeasurements(unittest.TestCase):
    def test_rss_is_one_unlabeled_kib_value_or_unavailable(self):
        self.assertEqual(measure.parse_rss_kib("  5892\n"), 5892)
        for output in ("", "RSS", "?", "-1", "12\n34", "42 KiB"):
            with self.subTest(output=output):
                self.assertIsNone(measure.parse_rss_kib(output))
        with patch("platform.system", return_value="Darwin"), \
                patch("subprocess.check_output", side_effect=FileNotFoundError) as ps:
            self.assertIsNone(measure.child_rss_kib(123))
            self.assertEqual(ps.call_args.args[0], ["ps", "-p", "123", "-o", "rss="])

    def test_summary_keeps_startup_and_actions_separate(self):
        def event(action, ms):
            return dict(action=action, paint_ms=ms, first_output_ms=ms / 2, decode_check_ms=1)

        runs = [{"events": [event("startup", 40), event("back", 1)]},
                {"events": [event("startup", 20), event("back", 5)]}]
        summary = measure.summarize(runs)
        self.assertEqual(summary["startup"]["paint_ms"],
                         dict(count=2, min=20, median=30, p95=40, max=40))
        self.assertEqual(summary["back"]["first_output_ms"]["median"], 1.5)
        self.assertEqual(measure.distribution(range(20, 0, -1))["p95"], 19)

    def test_first_output_is_distinct_from_split_content(self):
        pieces = []
        ui = SimpleNamespace(master=7, deadline=100, received=3, output_limit=100,
                             process=Mock(poll=Mock(return_value=None)),
                             decoder=codecs.getincrementaldecoder("utf-8")(),
                             stream=SimpleNamespace(feed=pieces.append),
                             text=lambda: "".join(pieces))
        chunks = [b"SCREEN \xc2", b"\xb7 NORMAL", b" First record"]
        with patch("time.monotonic", return_value=0), \
                patch("time.monotonic_ns", side_effect=[n * 10**6 for n in (1, 2, 4, 5, 8, 10)]), \
                patch("select.select", return_value=([7], [], [])), \
                patch("os.read", side_effect=chunks):
            result = measure.observe(ui, "startup", (measure.SCREEN, "First record"), 0)
        self.assertEqual(result, dict(action="startup", first_output_ms=1, paint_ms=10,
                                      decode_check_ms=4, bytes=len(b"".join(chunks))))

    def test_stale_marker_is_rejected_before_input(self):
        ui = Mock()
        ui.text.return_value = "First record · 1 marked"
        with self.assertRaisesRegex(RuntimeError, "already visible"):
            measure.Trial(ui).key("previous_row", "k", "First record", "1 marked")
        ui._write.assert_not_called()

    def test_session_bounds_stop_observation_before_decoding(self):
        ui = Mock(deadline=0, received=9, output_limit=9)
        ui.process.poll.return_value = None
        with patch("time.monotonic", return_value=1):
            with self.assertRaises(TimeoutError):
                measure.observe(ui, "mark", ("1 marked",), 0)
            ui.deadline = 10
            with patch("select.select", return_value=([7], [], [])), patch("os.read", return_value=b"x"):
                with self.assertRaisesRegex(RuntimeError, "output limit"):
                    measure.observe(ui, "mark", ("1 marked",), 0)
        ui.stream.feed.assert_not_called()


if __name__ == "__main__":
    unittest.main()
