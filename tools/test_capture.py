from pathlib import Path
import tempfile
import unittest

import pyte
from PIL import Image

from terminal_check import Screen, capture


class CaptureTests(unittest.TestCase):
    def test_screen_border_stays_double_without_font_fallback(self):
        screen = Screen(5, 3)
        pyte.Stream(screen).feed("╔═══╗\r\n║▀▄▌║\r\n╚═══╝")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "screen.png"
            scale = 2
            capture(screen, path)
            with Image.open(path) as image:
                def at(x, y):
                    return image.getpixel((x * scale, y * scale))

                foreground, background = (217, 224, 237), (18, 20, 30)
                for offset in (-2, 2):
                    for x in range(20, 54):
                        self.assertEqual(at(x, 22 + offset), foreground)
                    for y in range(25, 60):
                        self.assertEqual(at(17 + offset, y), foreground)
                self.assertEqual(at(25, 22), background)
                self.assertEqual(at(17, 43), background)
                self.assertEqual(at(25, 39), foreground)
                self.assertEqual(at(25, 46), background)
                self.assertEqual(at(35, 46), foreground)
                self.assertEqual(at(43, 47), foreground)
                self.assertEqual(at(49, 47), background)
