import gzip
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from mac_size import contributions, search_engines, verify_packs


class MacSizeTests(unittest.TestCase):
    def test_search_counts_one_engine_per_language_and_ignores_other_gzip(self):
        engines = [gzip.compress(b'pagefind_dcd\0asm' + bytes([i])) for i in range(34)]
        binary = gzip.compress(b'other') + b'gap'.join(engines)
        self.assertEqual(search_engines(binary), sum(map(len, engines)))
        with self.assertRaisesRegex(ValueError, 'duplicates'):
            search_engines(binary + engines[0])
        with self.assertRaisesRegex(ValueError, '34 distinct'):
            search_engines(b''.join(engines[1:]))

    def test_link_map_skips_dead_symbols_and_combines_crate_objects(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'arch.map'
            path.write_text('''# Object files:
[  1] /build/libparser-1234abcd.rlib(parser.o)
[  2] /build/moss.parser-1234abcd.rcgu.o
# Symbols:
0x1234  0x100 [  1] _read
0x1334  0x010 [  2] _write
# Dead Stripped Symbols:
0x9999  0x020 [  1] _gone
''')
            with path.open("ab") as stream:
                stream.write(b"\xc0")
            self.assertEqual(contributions(path), {'parser': 272})

    def test_staged_packs_must_ship_once_and_unchanged(self):
        with tempfile.TemporaryDirectory() as tmp:
            staged = Path(tmp)
            resources = staged / 'resources'
            resources.mkdir()
            for i in range(7):
                for folder in [staged, resources]:
                    (folder / f'{i}.bin').write_bytes(f'pack{i}'.encode())
            self.assertEqual(verify_packs(staged, resources, b'app'), 35)
            with self.assertRaisesRegex(ValueError, 'embedded'):
                verify_packs(staged, resources, b'app pack1')
            (resources / '1.bin').write_bytes(b'wrong')
            with self.assertRaisesRegex(ValueError, 'changed'):
                verify_packs(staged, resources, b'app')


if __name__ == '__main__':
    unittest.main()
