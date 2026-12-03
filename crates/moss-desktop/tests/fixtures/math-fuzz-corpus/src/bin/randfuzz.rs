// In-process randomized fuzzer. catch_unwind catches UNWINDING panics (reported).
// Stack overflows abort the process; the driver restarts us from the next seed.
use std::panic;

use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_parser::parser::parse;
use ratex_svg::{render_to_svg, SvgOptions};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

const TOKENS: &[&str] = &[
    "\\frac", "\\sqrt", "\\left", "\\right", "\\begin{matrix}", "\\end{matrix}",
    "\\begin{array}", "\\end{array}", "\\begin{cases}", "\\end{cases}", "\\text",
    "\\mathrm", "\\mathbf", "\\hat", "\\vec", "\\overline", "\\sum", "\\int", "\\prod",
    "\\lim", "\\binom", "\\substack", "\\overbrace", "\\underbrace", "\\color",
    "\\rule", "\\hspace", "\\raisebox", "\\textcircled", "\\genfrac", "\\not",
    "\\limits", "\\nolimits", "\\atop", "\\over", "\\choose", "\\middle", "\\big",
    "\\Bigg", "\\phantom", "\\smash", "\\stackrel", "\\xrightarrow", "\\href",
    "{", "}", "[", "]", "(", ")", "^", "_", "&", "\\\\", "$", "%", "#", "~", "\\",
    "a", "1", ".", "-", "|", "线", "́", "🎉", "\u{200d}", "\u{0}", "\u{202e}", " ",
    "\\begin{align}", "\\end{align}", "\\begin{pmatrix}", "\\end{bmatrix}",
    "1pt", "-1pt", "1e400pt", "nan", "inf", "0", "#zzz", "red",
];

fn main() {
    let start: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let count: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(20000);
    panic::set_hook(Box::new(|info| {
        eprintln!("PANIC_HOOK: {info}");
    }));

    let opts = SvgOptions {
        font_size: 40.0,
        padding: 10.0,
        stroke_width: 1.5,
        embed_glyphs: true,
        font_dir: String::new(),
    };

    for seed in start..start + count {
        let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
        let n = 1 + r.below(40);
        let mut s = String::new();
        for _ in 0..n {
            s.push_str(TOKENS[r.below(TOKENS.len())]);
        }
        // Report which seed we are on so an abort is attributable.
        println!("SEED {seed}");
        let sc = s.clone();
        let o = opts.clone();
        let res = panic::catch_unwind(move || {
            if let Ok(ast) = parse(&sc) {
                let dl = to_display_list(&layout(&ast, &LayoutOptions::default()));
                let _ = render_to_svg(&dl, &o);
            }
        });
        if res.is_err() {
            eprintln!("UNWIND PANIC seed={seed} input={s:?}");
        }
    }
    println!("DONE");
}
