import subprocess, random
BIN = "./target/release/ratex-spike"
random.seed(7)
MB = ["线", "注", "\U0001F389", "é", "́", "‍", "‮",
      "中", "ａ", "\U0001D54F", "ﬀ", "　", "﻿", "ｰ", "？"]

cases = []
for ch in MB:
    cases += [f"\\verb{ch}abc{ch}", f"\\verb{ch}abc", f"\\verb{ch}{ch}", f"\\verb{ch}",
              f"\\verb*{ch}x{ch}", f"\\verb{ch}线性{ch}"]

for s in [r"\ce{H2O}", r"\ce{", r"\ce{}", "\\ce{线}",
          "\\ce{H2O ->[\\text{注意}] X}", r"\ce{^{227}_{90}Th+}",
          r"\ce{\ce{\ce{", r"\pu{123 kJ//mol}", "\\pu{线}"]:
    cases.append(s)

TMPLS = [r"\frac{{{c}}}{{b}}", r"\sqrt[{c}]{{x}}", r"\href{{{c}}}{{x}}", r"\color{{{c}}}x",
         r"\text{{{c}}}", r"\begin{{{c}}}x\end{{{c}}}", r"\hspace{{{c}}}", r"\rule{{{c}}}{{1pt}}",
         r"\operatorname{{{c}}}", r"\def\x{{{c}}}\x", r"\newcommand{{\y}}{{{c}}}\y",
         "x^{c}", "x_{c}", "\\{c}", "{c}\\frac", r"\mathop{{{c}}}"]
for ch in MB:
    for t in TMPLS:
        cases.append(t.format(c=ch))

CMDS = [r"\frac", r"\verb", r"\ce", r"\text", r"\left", r"\begin", r"\def", r"\href",
        r"\sqrt", r"\color", r"\rule", "{", "}", "^", "_", "\\", "$", "&", "%"]
pool = CMDS + MB
for _ in range(6000):
    cases.append("".join(random.choice(pool) for _ in range(random.randint(1, 24))))

bad = []
for s in cases:
    try:
        p = subprocess.run([BIN], input=s.encode(), capture_output=True, timeout=15)
        if p.returncode not in (0, 3):
            bad.append((s, p.returncode, p.stderr.decode("utf-8", "replace")[:300]))
    except subprocess.TimeoutExpired:
        bad.append((s, "TIMEOUT", ""))

print(f"targeted cases: {len(cases)}   CRASHES: {len(bad)}")
for s, rc, e in bad[:25]:
    line = e.strip().splitlines()[0] if e.strip() else ""
    print(f"  rc={rc} input={s!r}\n     {line}")
