#!/usr/bin/env python3
"""Rebuilds crates/moss-build/data/katex/katex-fonts.tar.br, the `katex-fonts` data pack.

Usage: pack.py <dir of the KaTeX_*.ttf files, e.g. ratex-katex-fonts's fonts/>

The pack is a brotli stream of a tar of the .ttf files and FONT_NOTICE.txt, sorted and with fixed
metadata so the bytes only change when a font does. Pin the new sha256 in
crates/moss-build/src/infra/packs.rs.
"""
import io, pathlib, subprocess, sys, tarfile

src = pathlib.Path(sys.argv[1])
out = pathlib.Path(__file__).resolve().parents[2] / "crates/moss-build/data/katex/katex-fonts.tar.br"
buf = io.BytesIO()
with tarfile.open(fileobj=buf, mode="w", format=tarfile.USTAR_FORMAT) as tar:
    for ttf in sorted(p for p in src.iterdir() if p.suffix == ".ttf" or p.name == "FONT_NOTICE.txt"):
        info = tarfile.TarInfo(ttf.name)
        data = ttf.read_bytes()
        info.size, info.mode = len(data), 0o644
        tar.addfile(info, io.BytesIO(data))
out.write_bytes(subprocess.run(["brotli", "-q", "11", "-c"], input=buf.getvalue(), check=True, capture_output=True).stdout)
