#!/usr/bin/env python3
import subprocess, os, time
D = os.path.dirname(os.path.abspath(__file__))
BIN = os.path.join(D, "target/release/thread_stack")

def run(data, stack, timeout=20):
    if isinstance(data, str): data = data.encode()
    try:
        p = subprocess.run([BIN, str(stack)], input=data, capture_output=True, timeout=timeout)
        return p.returncode, p.stderr.decode("utf-8","replace").strip()[:160]
    except subprocess.TimeoutExpired:
        return "TIMEOUT", ""

def bisect(mk, hi, label, stack):
    if run(mk(hi), stack)[0] in (0,3):
        print(f"  {label} @{stack//1024}KB: no crash up to n={hi}"); return
    lo = 1
    while lo < hi:
        mid = (lo+hi)//2
        if run(mk(mid), stack)[0] in (0,3): lo = mid+1
        else: hi = mid
    rc, err = run(mk(lo), stack)
    print(f"  {label} @{stack//1024}KB: CRASH at n={lo} rc={rc} :: {err.splitlines()[0] if err else ''}")

VECTORS = [
    (lambda n: "a" + "́"*n, 8000, "combining U+0301 after 'a'"),
    (lambda n: "a" + "̀́̂̃"*(n//4+1), 8000, "mixed combining"),
    (lambda n: r"\hat{"*n + "x" + "}"*n, 8000, "nested \\hat{}"),
    (lambda n: r"\vec{"*n + "x" + "}"*n, 8000, "nested \\vec{}"),
    (lambda n: r"\tilde{"*n + "x" + "}"*n, 8000, "nested \\tilde{}"),
    (lambda n: r"\overline{"*n + "x" + "}"*n, 8000, "nested \\overline{}"),
    (lambda n: r"\underline{"*n + "x" + "}"*n, 8000, "nested \\underline{}"),
    (lambda n: r"\overbrace{"*n + "x" + "}"*n, 8000, "nested \\overbrace{}"),
    (lambda n: r"\frac{"*n + "a" + "}{b}"*n, 8000, "nested \\frac"),
    (lambda n: "{"*n + "x" + "}"*n, 80000, "balanced braces"),
    (lambda n: r"\sqrt{"*n + "x" + "}"*n, 8000, "nested \\sqrt"),
    (lambda n: r"\left("*n+"x"+r"\right)"*n, 8000, "nested \\left("),
    (lambda n: "x"+"^{"*n+"y"+"}"*n, 8000, "nested ^{}"),
    (lambda n: r"\text{"+"a"+"́"*n+"}", 8000, "combining inside \\text"),
    (lambda n: r"\begin{matrix}"+ "́"*n +r"\end{matrix}", 8000, "combining in matrix"),
    (lambda n: "ํ"*n, 8000, "thai combining"),
    (lambda n: "न" + "ि"*n, 8000, "devanagari base+matras"),
    (lambda n: "ᄀ"+"́"*n, 8000, "hangul jamo + combining"),
    (lambda n: "中"+"́"*n, 8000, "CJK base + combining"),
]

for stack in (8*1024*1024, 2*1024*1024, 512*1024):
    print(f"\n=== stack={stack//1024}KB ===")
    for mk, hi, label in VECTORS:
        bisect(mk, hi, label, stack)
