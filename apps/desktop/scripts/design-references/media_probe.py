"""Probe remote media without downloading whole videos.

Usage: python3 -I media_probe.py <media.tsv> <outdir> <filter: e.g. html:mp4 | module:mp4 | *:jpg,png,webp,svg> [--frames]

Per row writes one JSON line to <outdir>/probe.jsonl:
 video: codec, profile, pix_fmt, w, h, fps, duration, bitrate, audio, format/stream tags, keyframes in first 4 s,
        moov_first, provenance markers found in the first and last 1 MB.
 image: downloaded to <outdir>/files/, `magick identify` geometry/alpha/colorspace and any software/xmp/exif properties,
        provenance markers in the file bytes.
With --frames, saves video frames at 2%, 50% and 98% to <outdir>/frames/<id>-NN.jpg (320px wide).
Provenance markers are byte strings only; a hit is a lead, not proof of how a file was made.
"""
import json, os, subprocess, sys, urllib.request

MARKERS = [b"c2pa", b"jumb", b"Adobe", b"After Effects", b"Premiere", b"Media Encoder", b"Photoshop", b"Lavf", b"Lavc", b"HandBrake",
           b"DaVinci", b"Blender", b"Cinema 4D", b"Cavalry", b"Rive", b"Runway", b"Sora", b"Veo", b"Kling", b"Midjourney", b"OpenAI",
           b"Google", b"Firefly", b"Framer", b"Figma", b"Apple", b"Core Media", b"x264", b"x265", b"Mainconcept", b"Topaz", b"Luma", b"Higgsfield"]
UA = {"User-Agent": "Mozilla/5.0 reference-research"}


def rng(url, spec):
    return urllib.request.urlopen(urllib.request.Request(url, headers={**UA, "Range": spec}), timeout=60).read()


def markers(blob):
    return sorted({m.decode() for m in MARKERS if m in blob})


def run(cmd, timeout=180):
    try:
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        raise RuntimeError(f"{cmd[0]} failed: timed out after {timeout}s")
    if p.returncode:
        raise RuntimeError(f"{cmd[0]} failed: {p.stderr[:120]}")
    return p.stdout


def video(url, uid, out, frames):
    j = json.loads(run(["ffprobe", "-v", "error", "-print_format", "json", "-show_format", "-show_streams", url]) or "{}")
    vs = [s for s in j.get("streams", []) if s.get("codec_type") == "video"]
    v = vs[0] if vs else {}
    fmt = j.get("format", {})
    kf = run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-read_intervals", "%+4", "-show_entries", "packet=flags", "-of", "csv=p=0", url])
    pk = [l for l in kf.split("\n") if l.strip()]
    head = rng(url, "bytes=0-1048575")
    size = int(fmt.get("size") or 0)
    tail = rng(url, f"bytes={max(size - 1048576, 0)}-") if size > 1048576 else b""
    num, _, den = (v.get("avg_frame_rate") or "0/1").partition("/")
    rec = {"id": uid, "kind": "video", "codec": v.get("codec_name"), "profile": v.get("profile"), "pix_fmt": v.get("pix_fmt"),
           "w": v.get("width"), "h": v.get("height"), "fps": round(float(num) / float(den or 1), 2) if num else None,
           "duration": round(float(fmt.get("duration") or 0), 2), "bytes": size, "bitrate_kbps": round(int(fmt.get("bit_rate") or 0) / 1000),
           "audio": any(s.get("codec_type") == "audio" for s in j.get("streams", [])),
           "format_tags": fmt.get("tags", {}), "stream_tags": v.get("tags", {}),
           "packets_first_4s": len(pk), "keyframes_first_4s": sum(1 for l in pk if "K" in l),
           "moov_first": head.find(b"moov") != -1 and (head.find(b"mdat") == -1 or head.find(b"moov") < head.find(b"mdat")),
           "markers": markers(head + tail)}
    if frames and rec["duration"]:
        os.makedirs(os.path.join(out, "frames"), exist_ok=True)
        for n, pct in enumerate((0.02, 0.5, 0.98)):
            run(["ffmpeg", "-v", "error", "-y", "-ss", f"{rec['duration'] * pct:.2f}", "-i", url, "-frames:v", "1", "-vf", "scale=320:-2",
                 os.path.join(out, "frames", f"{uid}-{n}.jpg")])
    return rec


def image(url, uid, out):
    os.makedirs(os.path.join(out, "files"), exist_ok=True)
    path = os.path.join(out, "files", uid + "." + url.rsplit(".", 1)[-1])
    blob = urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=60).read()
    open(path, "wb").write(blob)
    ident = run(["magick", "identify", "-format", "%m|%w|%h|%[channels]|%[colorspace]|%Q", path + "[0]"]).split("|")
    props = run(["magick", "identify", "-verbose", path + "[0]"])
    keep = [l.strip() for l in props.split("\n") if any(k in l.lower() for k in ("software", "creator", "xmp", "exif:make", "exif:model", "generator", "comment", "icc:description", "png:text", "parameters", "dream", "prompt"))]
    return {"id": uid, "kind": "image", "bytes": len(blob), "format": ident[0] if ident else "", "w": ident[1] if len(ident) > 1 else "",
            "h": ident[2] if len(ident) > 2 else "", "channels": ident[3] if len(ident) > 3 else "", "colorspace": ident[4] if len(ident) > 4 else "",
            "quality": ident[5] if len(ident) > 5 else "", "props": keep[:12], "markers": markers(blob)}


def main():
    tsv, out, filt = sys.argv[1], sys.argv[2], sys.argv[3]
    frames = "--frames" in sys.argv
    src, _, types = filt.partition(":")
    types = set(types.split(","))
    os.makedirs(out, exist_ok=True)
    done = set()
    pf = os.path.join(out, "probe.jsonl")
    if os.path.exists(pf):  # resumable
        done = {json.loads(l)["id"] for l in open(pf) if l.strip()}
    rows = [l.rstrip("\n").split("\t") for l in open(tsv)][1:]
    with open(pf, "a") as f:
        for r in rows:
            source, typ, bp, _size, chapter, layer, url = r
            if (src != "*" and source != src) or typ not in types:
                continue
            uid = url.rsplit("/", 1)[-1].rsplit(".", 1)[0]
            if uid in done:
                continue
            try:
                rec = video(url, uid, out, frames) if typ in ("mp4", "webm", "mov") else image(url, uid, out)
            except Exception as e:
                rec = {"id": uid, "error": f"{type(e).__name__}: {str(e)[:120]}"}
            rec.update({"source": source, "bp": bp, "chapter": chapter, "layer": layer, "url": url})
            f.write(json.dumps(rec) + "\n")
            f.flush()
            print(uid, rec.get("kind"), rec.get("w"), rec.get("h"), rec.get("markers"), flush=True)


main()
