// Timing/complexity scaling + catch_unwind reachability + determinism probes.
use std::panic;
use std::time::Instant;

use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_parser::parser::parse;
use ratex_svg::{render_to_svg, SvgOptions};

fn opts() -> SvgOptions {
    SvgOptions {
        font_size: 40.0,
        padding: 10.0,
        stroke_width: 1.5,
        embed_glyphs: true,
        font_dir: String::new(),
    }
}

fn render(s: &str) -> Option<String> {
    let ast = parse(s).ok()?;
    let dl = to_display_list(&layout(&ast, &LayoutOptions::default()));
    Some(render_to_svg(&dl, &opts()))
}

fn time_it(label: &str, s: &str) {
    let t = Instant::now();
    let r = render(s);
    let d = t.elapsed();
    println!(
        "{:>10.1}ms  in={:>9}B out={:>9}B  {}",
        d.as_secs_f64() * 1000.0,
        s.len(),
        r.as_ref().map(|x| x.len()).unwrap_or(0),
        label
    );
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();

    if mode == "timing" {
        println!("--- linear scaling: 'x+' repeated ---");
        for n in [1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 64_000, 128_000] {
            time_it(&format!("x+ *{n}"), &"x+".repeat(n));
        }
        println!("--- matrix cells ---");
        for n in [10, 20, 40, 80, 160] {
            let m = format!(
                r"\begin{{matrix}}{}\end{{matrix}}",
                vec![vec!["x"; n].join("&"); n].join(r"\\")
            );
            time_it(&format!("matrix {n}x{n} ({} cells)", n * n), &m);
        }
        println!("--- nested frac (under parser limit) ---");
        for n in [50, 100, 200, 400, 500] {
            time_it(&format!("frac^{n}"), &format!("{}a{}", r"\frac{".repeat(n), "}{b}".repeat(n)));
        }
        println!("--- combining marks (layout accent recursion) ---");
        for n in [100, 500, 1000, 2000, 4000] {
            time_it(&format!("a + {n} combining"), &format!("a{}", "\u{301}".repeat(n)));
        }
        println!("--- \\! spacing ---");
        for n in [1_000, 10_000, 100_000, 500_000] {
            time_it(&format!("\\! *{n}"), &r"\!".repeat(n));
        }
        return;
    }

    if mode == "catch" {
        // Is a stack overflow catchable? (Expect: NO — process aborts.)
        println!("attempting catch_unwind around a 4200-deep combining-mark input...");
        let input = format!("a{}", "\u{301}".repeat(4200));
        let r = panic::catch_unwind(|| render(&input));
        println!("catch_unwind RETURNED: {:?}", r.map(|x| x.map(|s| s.len())));
        println!("(if you see this line, the overflow was survivable)");
        return;
    }

    if mode == "determinism" {
        let cases = [
            r"\mathrm{Attn}(Q,K,V)=\mathrm{softmax}\left(\frac{QK^\top}{\sqrt{d}}\right)V",
            r"\text{线性回归法}",
            r"\text{🎉}",
            r"S_t = \sum_{i \le t} \phi(k_i) v_i^\top",
        ];
        for c in cases {
            let a = render(c).unwrap();
            let b = render(c).unwrap();
            let d = render(c).unwrap();
            let same = a == b && b == d;
            // simple hash
            let h = a.bytes().fold(1469598103934665603u64, |h, b| {
                (h ^ b as u64).wrapping_mul(1099511628211)
            });
            println!("in-process 3x identical={} len={} fnv={:016x}  {}", same, a.len(), h, c);
        }
        return;
    }

    if mode == "equations" {
        let cases: [(&str, &str); 3] = [
            ("attn", r"\mathrm{Attn}(Q,K,V)=\mathrm{softmax}\left(\frac{QK^\top}{\sqrt{d}}\right)V"),
            ("st", r"S_t = \sum_{i \le t} \phi(k_i) v_i^\top, \qquad z_t = \sum_{i \le t} \phi(k_i)"),
            ("ot", r"o_t = \frac{\phi(q_t)^\top S_t}{\phi(q_t)^\top z_t}"),
            ];
        for (name, c) in cases {
            let svg = render(c).expect("render failed");
            std::fs::write(format!("out/{name}.svg"), &svg).unwrap();
            println!("wrote out/{name}.svg ({} bytes)", svg.len());
        }
        // CJK cases
        for (name, c) in [
            ("cjk_text", r"\text{线性回归法}"),
            ("cjk_bare", "线性回归法"),
            ("cjk_mathrm", r"\mathrm{回归法}"),
            ("cjk_sub", r"S_{\text{线性}} = \sum_i \phi(k_i)"),
            ("emoji", r"\text{🎉 fire 🔥}"),
            ("arabic", r"\text{مرحبا}"),
        ] {
            match render(c) {
                Some(svg) => {
                    std::fs::write(format!("out/{name}.svg"), &svg).unwrap();
                    println!("wrote out/{name}.svg ({} bytes)", svg.len());
                }
                None => println!("PARSE FAILED: {name}"),
            }
        }
        return;
    }

    eprintln!("usage: probe timing|catch|determinism|equations");
}
