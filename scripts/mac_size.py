"""Measure shipped bytes. Scan a single architecture at a time, including on Linux."""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import zlib


def search_engines(binary):
    # Pagefind prepends its marker before gzipping each language's browser engine.
    engines = collections.Counter()
    for match in re.finditer(b'\x1f\x8b\x08', binary):
        chunk = binary[match.start():match.start() + 1024 * 1024]
        decoder = zlib.decompressobj(31)
        try:
            data = decoder.decompress(chunk, 8 * 1024 * 1024)
        except zlib.error:
            continue
        if decoder.eof and data.startswith(b'pagefind_dcd\0asm'):
            engines[chunk[:len(chunk) - len(decoder.unused_data)]] += 1
    if len(engines) != 34:
        raise ValueError(f'Expected 34 distinct Pagefind engines, found {len(engines)}')
    excess = sum(len(blob) * (count - 1) for blob, count in engines.items())
    if excess:
        raise ValueError(f'Pagefind duplicates {excess:,} bytes in one architecture')
    return sum(map(len, engines))


def sections(binary, arch):
    magic, cpu = struct.unpack_from('<II', binary)
    if magic != 0xfeedfacf or cpu != {'arm64': 0x100000c, 'x86_64': 0x1000007}[arch]:
        raise ValueError(f'Expected a thin {arch} Mach-O')
    sizes = collections.Counter()
    offset = 32
    for _ in range(struct.unpack_from('<I', binary, 16)[0]):
        command, length = struct.unpack_from('<II', binary, offset)
        if command == 0x19:  # LC_SEGMENT_64
            for index in range(struct.unpack_from('<I', binary, offset + 64)[0]):
                name, _, size, file_offset = struct.unpack_from('<16s24sQI', binary, offset + 72 + index * 80)
                if file_offset:
                    sizes[name.rstrip(b'\0').decode()] += size
        offset += length
    if not sizes['__text']:
        raise ValueError('Missing machine code')
    return sizes


def contributions(path):
    # ThinLTO can inline across crates. Linked symbol sizes are attribution only.
    objects, totals = {}, collections.Counter()
    # ld prints raw bytes for literal data after the object index.
    with path.open(encoding="utf-8", errors="replace") as stream:
        for line in stream:
            if line.startswith('# Dead Stripped'):
                break
            obj = re.match(r'\[\s*(\d+)\]\s+(.+)', line)
            if obj:
                crate = re.search(r'(?:^|/)(?:moss\.|lib)?([\w-]+)-[a-f0-9]{8,}(?:\.|\()', obj[2])
                objects[obj[1]] = crate[1] if crate else 'other'
            symbol = re.match(r'0x\w+\s+(0x\w+)\s+\[\s*(\d+)\]', line)
            if symbol:
                totals[objects.get(symbol[2], 'other')] += int(symbol[1], 16)
    if not totals:
        raise ValueError(f'Cannot read linker map {path.name}')
    return dict(totals.most_common())


def verify_packs(staged, resources, binary):
    files = sorted(staged.glob('*.bin'))
    if len(files) != 7:
        raise ValueError('Expected seven staged Mac packs')
    for path in files:
        data = path.read_bytes()
        if (resources / path.name).read_bytes() != data:
            raise ValueError(f'Pack changed in the bundle: {path.name}')
        if data in binary:
            raise ValueError(f'Pack still embedded: {path.name}')
    return sum(p.stat().st_size for p in files)


def report():
    temp = Path(os.environ['RUNNER_TEMP'])
    app_dir = Path(os.environ['APP_DIR'])
    app = app_dir / 'moss.app'
    dmg, = Path(os.environ['DMG_DIR']).glob('*.dmg')
    sizes = {'universal.dmg': dmg.stat().st_size,
             'universal.app': sum(p.stat().st_size for p in app.rglob('*') if p.is_file())}
    linked = {}
    for arch, rust_arch in [('arm64', 'aarch64'), ('x86_64', 'x86_64')]:
        root = temp / f'thin-{arch}/moss.app/Contents'
        binary = (root / 'MacOS/moss').read_bytes()
        parts = sections(binary, arch)
        sizes.update({
            f'{arch}.executable': len(binary),
            f'{arch}.code': parts['__text'],
            f'{arch}.constants': parts['__const'],
            f'{arch}.search_wasm': search_engines(binary),
            f'{arch}.update': (app_dir / f'moss-{rust_arch}.app.tar.gz').stat().st_size,
            f'{arch}.dmg': Path(f'moss-{arch}.dmg').stat().st_size,
        })
        sizes['shared.packs'] = verify_packs(Path(os.environ['STAGED_PACKS']), root / 'Resources/packs', binary)
        linked[arch] = contributions(temp / f'{rust_arch}.map')
    return dict(commit=os.environ['GITHUB_SHA'], rust=subprocess.check_output(['rustc', '-V'], text=True).strip(),
                profile='release-optimized', bytes=sizes, linked_symbols=linked,
                dmg_sha256=hashlib.sha256(dmg.read_bytes()).hexdigest())


def summary(current, previous):
    print('### Mac release size')
    if previous:
        print(f"Comparing {previous['commit'][:12]} to {current['commit'][:12]}\n")
    print('| Measurement | Bytes | Change |')
    print('|---|---:|---:|')
    for key, value in current['bytes'].items():
        base = previous.get('bytes', {}).get(key)
        change = f'{value - base:+,}' if base is not None else '—'
        print(f'| {key} | {value:,} | {change} |')
    if previous and any(current.get(k) != previous.get(k) for k in ('rust', 'profile')):
        print('Compiler or profile differs or is unknown. Rebuild both revisions before attributing costs.')
    for arch, totals in current['linked_symbols'].items():
        base = previous.get('linked_symbols', {}).get(arch, {})
        if not base:
            print(f'\nLargest linked symbol totals ({arch})\n')
            for name, size in list(totals.items())[:10]:
                print(f'- {name} {size:,} bytes')
            continue
        changes = {k: totals.get(k, 0) - base.get(k, 0) for k in totals.keys() | base.keys()}
        print(f'\nLargest linked symbol changes ({arch})\n')
        for name in sorted(changes, key=lambda k: -abs(changes[k]))[:10]:
            if changes[name]:
                print(f'- {name} {changes[name]:+,} bytes')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--check-search', type=Path)
    parser.add_argument('--current', type=Path)
    parser.add_argument('--base', type=Path)
    args = parser.parse_args()
    if args.check_search:
        print('Pagefind bytes', search_engines(args.check_search.read_bytes()))
    else:
        current = json.loads(args.current.read_text()) if args.current else report()
        if not args.current:
            Path('mac-size.json').write_text(json.dumps(current, indent=2) + '\n')
        summary(current, json.loads(args.base.read_text()) if args.base else {})
