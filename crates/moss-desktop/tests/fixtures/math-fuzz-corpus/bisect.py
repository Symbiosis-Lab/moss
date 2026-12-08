#!/usr/bin/env python3
import subprocess, os, sys, time
BIN = os.path.join(os.path.dirname(os.path.abspath(__file__)), "target/release/ratex-spike")

def run(data, timeout=15):
    if isinstance(data, str): data = data.encode()
    t0=time.time()
    try:
        p = subprocess.run([BIN], input=data, capture_output=True, timeout=timeout)
        return p.returncode, round(time.time()-t0,3), p.stderr.decode("utf-8","replace").strip()[:200]
    except subprocess.TimeoutExpired:
        return "TIMEOUT", timeout, ""

def bisect(mk, lo, hi, label):
    # find smallest n in [lo,hi] that crashes
    if run(mk(hi))[0] in (0,3):
        print(f"{label}: no crash up to n={hi}"); return None
    while lo < hi:
        mid = (lo+hi)//2
        rc,_,_ = run(mk(mid))
        if rc in (0,3): lo = mid+1
        else: hi = mid
    rc,dt,err = run(mk(lo))
    print(f"{label}: SMALLEST CRASHING n={lo} rc={rc} dt={dt}s :: {err.splitlines()[0] if err else ''}")
    return lo

print("=== stack overflow vectors ===")
bisect(lambda n: "a" + "́"*n, 1, 6000, "combining marks after 'a'")
bisect(lambda n: "́"*n, 1, 6000, "bare combining marks")
bisect(lambda n: r"\text{" + "a"+"́"*n + "}", 1, 6000, "combining inside \\text")
bisect(lambda n: r"\frac{"*n + "a" + "}{b}"*n, 1, 6000, "balanced nested frac")
bisect(lambda n: "{"*n + "x" + "}"*n, 1, 60000, "balanced braces")
bisect(lambda n: r"\sqrt{"*n + "x" + "}"*n, 1, 6000, "nested sqrt")
bisect(lambda n: "x"+"^{"*n+"y"+"}"*n, 1, 6000, "nested superscript")
bisect(lambda n: r"\left("*n + "x" + r"\right)"*n, 1, 6000, "nested \\left(")
bisect(lambda n: "("*n + "x" + ")"*n, 1, 60000, "plain parens")
bisect(lambda n: r"\mathbf{"*n + "x" + "}"*n, 1, 6000, "nested \\mathbf")
bisect(lambda n: r"\text{"*n + "x" + "}"*n, 1, 6000, "nested \\text")
bisect(lambda n: "-"*n, 1, 60000, "long minus run")
bisect(lambda n: "="*n, 1, 60000, "long equals run")
bisect(lambda n: r"\overline{"*n+"x"+"}"*n, 1, 6000, "nested overline")
