#!/usr/bin/env python3
import subprocess, time, os, sys, json

BIN = os.path.join(os.path.dirname(os.path.abspath(__file__)), "target/release/ratex-spike")
TIMEOUT = 10.0

cases = []
def c(name, data):
    if isinstance(data, str): data = data.encode("utf-8")
    cases.append((name, data))

# --- 1. unbalanced / structural ---
for s in [r"\frac{a", "{", "}", r"\left(", r"\begin{matrix}", r"\right)",
          r"\left(\right", r"\left", r"\right", r"\frac", r"\frac{}{}",
          r"\begin{align} x", r"\begin{a}x\end{b}", r"\end{matrix}",
          r"\begin{matrix}\end{pmatrix}", r"\begin", r"\end", r"\begin{}",
          r"\left(\frac{a}{\right)", r"\sqrt", r"\sqrt[", r"\sqrt[3", r"^", "_",
          r"\frac{a}{b", r"\text{", r"\text", r"\overbrace", r"\substack{",
          r"\begin{array}{c", r"\begin{array}", r"\begin{cases}",
          ]:
    c("struct:"+repr(s), s)

# --- 2. empty / whitespace / backslash ---
for s in ["", " ", "\t\n  \r\n", "\\", "\\\\", "\\\\\\\\", "\\\\\\\\\\\\\\\\",
          "%comment", "% \\frac{a", "&", "&&&&", "#", "##1", "~", "$", "$$", "@"]:
    c("empty:"+repr(s), s)

# --- 3. unknown commands ---
for s in [r"\notacommand{x}", r"\foo\bar\baz", r"\zzz", r"\Frac{a}{b}",
          r"\begin{notanenv}x\end{notanenv}", r"\csname\endcsname",
          r"\def\x{y}\x", r"\newcommand{\x}{y}\x", r"\catcode`\a=13",
          r"\input{/etc/passwd}", r"\include{x}", r"\write18{ls}",
          r"\expandafter\x\y", r"\let\x\y", r"\relax", r"\par"]:
    c("unknown:"+repr(s), s)

# --- 4. deep nesting ---
for n in [50, 100, 500, 1000, 5000]:
    c(f"nest:frac{n}", (r"\frac{" * n) + "a" + ("}{b}" * n))
for n in [100, 1000, 10000, 50000]:
    c(f"nest:brace{n}", "{" * n + "x" + "}" * n)
for n in [100, 1000]:
    c(f"nest:sqrt{n}", (r"\sqrt{" * n) + "x" + ("}" * n))
    c(f"nest:sup{n}", "x" + ("^{" * n) + "y" + ("}" * n))
    c(f"nest:left{n}", (r"\left(" * n) + "x" + (r"\right)" * n))
c("nest:unbal_brace10000", "{" * 10000)
c("nest:unbal_frac1000", r"\frac{" * 1000)

# --- 5. CJK ---
for s in [r"\text{线性回归法}", "线性回归法", r"\mathrm{回归法}",
          r"x_{线性}", r"x^{回归法}", r"\frac{线性}{回归法}",
          r"\text{日本語のテキスト}", r"\text{한국어}",
          r"\sqrt{中文}", r"\mathbf{中}", r"\text{中 English 混排}",
          "线", "　", r"\text{　}", r"\begin{matrix}中&文\\测&试\end{matrix}"]:
    c("cjk:"+repr(s), s)

# --- 6. unicode adversarial ---
c("uni:emoji", "\U0001F600\U0001F937‍♂️")
c("uni:emoji_text", r"\text{🎉🔥}")
c("uni:arabic", r"\text{مرحبا بالعالم}")
c("uni:hebrew", r"\text{שלום עולם}")
c("uni:rtl_mixed", r"\text{abc مرحبا 123}")
c("uni:zwj", "a‍b‌c​d")
c("uni:combining", "é̂̃̄̅" * 20)
c("uni:combining_heavy", "a" + "́" * 5000)
c("uni:lone_surrogate_bytes", b"\\text{\xed\xa0\x80}")
c("uni:invalid_utf8", b"\\text{\xff\xfe\xfd}")
c("uni:overlong", b"\\frac{\xc0\x80}{b}")
c("uni:bom", "﻿\\frac{a}{b}")
c("uni:rlo", "‮abc‬")
c("uni:nul", b"\\frac{a\x00b}{c}")
c("uni:nul_only", b"\x00")
c("uni:ctrl", b"\x01\x02\x03\x07\x0b\x0c\x1b[31m")
c("uni:high_planes", "\U000103A0\U0001D400\U0001D7FF")
c("uni:math_alnum", "\U0001D49C\U0001D4B5")
c("uni:tags", "\U000E0041\U000E007F")
c("uni:variation", "❤️❤︎")
c("uni:noncharacter", "￿￾")

# --- 7. long / pathological ---
c("long:1MB_xplus", "x+" * 500_000)
c("long:100k_xplus", "x+" * 50_000)
c("path:bang1000", r"\!" * 1000)
c("path:bang100k", r"\!" * 100_000)
c("path:carets", "^" * 100)
c("path:carets10k", "^" * 10000)
c("path:sub_open", "_{" * 5000)
c("path:amp", "&" * 10000)
c("path:backslash10k", "\\" * 10000)
c("path:matrix_wide", r"\begin{matrix}" + "&".join(["x"]*2000) + r"\end{matrix}")
c("path:matrix_tall", r"\begin{matrix}" + r"\\".join(["x"]*2000) + r"\end{matrix}")
c("path:matrix_big", r"\begin{matrix}" + r"\\".join(["&".join(["x"]*100)]*100) + r"\end{matrix}")
c("path:rule_huge", r"\rule{1000000pt}{1000000pt}")
c("path:hspace_huge", r"\hspace{99999999pt}")
c("path:scriptsize_deep", r"\scriptstyle" * 1000 + "x")
c("path:genfrac", r"\genfrac{}{}{}{}{a}{b}")
c("path:huge_exp", "x" + "^{x" * 200 + "}" * 200)
c("path:big_num", r"\rule{1e309pt}{1pt}")
c("path:nan_size", r"\hspace{nanpt}")
c("path:neg_size", r"\hspace{-99999999pt}")
c("path:array_cols", r"\begin{array}{" + "c"*10000 + "}x\\end{array}")
c("path:color_bad", r"\color{#zzzzzz}x")
c("path:raisebox", r"\raisebox{1e400pt}{x}")

# --- 8. linear-attention equations ---
c("real:attn", r"\mathrm{Attn}(Q,K,V)=\mathrm{softmax}\left(\frac{QK^\top}{\sqrt{d}}\right)V")
c("real:st", r"S_t = \sum_{i \le t} \phi(k_i) v_i^\top, \qquad z_t = \sum_{i \le t} \phi(k_i)")
c("real:ot", r"o_t = \frac{\phi(q_t)^\top S_t}{\phi(q_t)^\top z_t}")

results = []
for name, data in cases:
    t0 = time.time()
    try:
        p = subprocess.run([BIN], input=data, capture_output=True, timeout=TIMEOUT)
        dt = time.time() - t0
        rc = p.returncode
        err = p.stderr.decode("utf-8", "replace")
        results.append(dict(name=name, rc=rc, dt=round(dt,3),
                            out=len(p.stdout), err=err.strip()[:800],
                            inlen=len(data)))
    except subprocess.TimeoutExpired:
        results.append(dict(name=name, rc="TIMEOUT", dt=TIMEOUT, out=0, err="", inlen=len(data)))

with open(os.path.join(os.path.dirname(BIN), "..", "..", "fuzz_results.json"), "w") as f:
    json.dump(results, f, indent=1)

bad = [r for r in results if r["rc"] not in (0, 3)]
slow = [r for r in results if isinstance(r["dt"], float) and r["dt"] > 1.0]
print(f"total={len(results)}  ok={sum(1 for r in results if r['rc']==0)}  "
      f"parse_err={sum(1 for r in results if r['rc']==3)}  BAD={len(bad)}  slow>1s={len(slow)}")
print("\n=== CRASHES / TIMEOUTS ===")
for r in bad:
    print(f"\n[{r['name']}] rc={r['rc']} dt={r['dt']}s inlen={r['inlen']}")
    if r["err"]: print("  " + r["err"].replace("\n", "\n  "))
print("\n=== SLOW (>1s) ===")
for r in sorted(slow, key=lambda r: -r["dt"]):
    print(f"  {r['dt']:7.3f}s  rc={r['rc']}  {r['name']}")
