"""Pull C2PA manifest fields out of every probed file that carried a c2pa marker.

Usage: python3 -I c2pa_scan.py <out.tsv> <probe.jsonl> [probe.jsonl ...]
Reads image bytes from <probe dir>/files/ when present, else fetches the URL. Decodes the CBOR text values of
model_name, name, softwareAgent and version near the manifest, plus the digitalSourceType and timestamps.
Byte-level extraction, not signature validation: a manifest's presence is reported, its validity is not checked.
"""
import json, os, re, sys, urllib.request

# Manifest assertions are CBOR: a text key is followed by a text value whose first byte is its length header
# (0x60 + n for n < 24, or 0x78 then one length byte). Reading that header yields the exact string.
CBOR_KEYS = {"model": b"model_name", "name": b"name", "software_agent": b"softwareAgent", "version": b"version"}
PATTERNS = {
    "source_type": rb"(trainedAlgorithmicMedia|compositeWithTrainedAlgorithmicMedia|algorithmicMedia|digitalCapture|compositeSynthetic|minorHumanEdits)",
    "when": rb"(20\d\d-\d\d-\d\dT\d\d:\d\d:\d\dZ)",
}


def cbor_values(seg, key):
    """Every text value that follows the CBOR text key `key` in `seg`."""
    head = bytes([0x60 + len(key)]) + key if len(key) < 24 else b"\x78" + bytes([len(key)]) + key
    vals, i = set(), seg.find(head)
    while i != -1:
        j = i + len(head)
        if j < len(seg) and 0x60 <= seg[j] < 0x78:
            n, j = seg[j] - 0x60, j + 1
        elif j + 1 < len(seg) and seg[j] == 0x78:
            n, j = seg[j + 1], j + 2
        else:
            n = 0
        if n:
            vals.add(seg[j:j + n].decode("utf-8", "replace"))
        i = seg.find(head, i + 1)
    return vals


out = open(sys.argv[1], "w")
out.write("id\tkind\tsource\tlayer\t" + "\t".join(list(CBOR_KEYS) + list(PATTERNS)) + "\n")
for pf in sys.argv[2:]:
    d = os.path.dirname(pf)
    for line in open(pf):
        r = json.loads(line)
        if "c2pa" not in r.get("markers", []):
            continue
        local = [os.path.join(d, "files", f) for f in os.listdir(os.path.join(d, "files"))] if os.path.isdir(os.path.join(d, "files")) else []
        local = [p for p in local if os.path.basename(p).startswith(r["id"] + ".")]
        b = open(local[0], "rb").read() if local else urllib.request.urlopen(urllib.request.Request(r["url"], headers={"User-Agent": "Mozilla/5.0"}), timeout=120).read()
        i = b.find(b"c2pa")
        seg = b[max(i - 4096, 0): i + 120000]
        vals = [";".join(sorted(cbor_values(seg, k)))[:120] for k in CBOR_KEYS.values()]
        vals += [";".join(sorted({m.group(1).decode() for m in re.finditer(pat, seg)})) for pat in PATTERNS.values()]
        out.write("\t".join([r["id"], r.get("kind", ""), r.get("source", ""), r.get("layer", "")] + vals) + "\n")
        print(r["id"][:10], r.get("layer", "")[:20], vals[0], vals[-2], flush=True)
out.close()
