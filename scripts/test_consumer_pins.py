"""Regression cases for the compiler / consumer version boundary."""
from pathlib import Path
import tempfile
import unittest

from check_consumers import verify_pin


class ConsumerPins(unittest.TestCase):
    def test_require_exact_release_in_every_entry_point(self):
        with tempfile.TemporaryDirectory() as root:
            base = Path(root)
            tag = 'v0.10.0-beta.4'
            files = {'.github/workflows/ci.yml': f'  NOKYMA_VERSION: "{tag}"',
                     'Dockerfile': f'ARG NOKYMA_VERSION={tag}',
                     'docs/wiki/Home.md': f'Compiler `{tag}`',
                     'docs/wiki/Inicio-ES.md': f'Compilador `{tag}`'}
            for name, text in files.items():
                (base / name).parent.mkdir(exist_ok=True, parents=True)
                (base / name).write_text(text)
            verify_pin(base, tag)
            for name, text in files.items():
                with self.subTest(name=name):
                    (base / name).write_text(text.replace(tag, tag + '0'))
                    with self.assertRaises(ValueError):
                        verify_pin(base, tag)
                    (base / name).write_text(text)


if __name__ == '__main__':
    unittest.main()
