// Render on a spawned thread with a configurable stack size (argv[1] bytes),
// mimicking moss doing this work off the main thread (Tauri command / rayon worker).
use std::io::Read;

use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_parser::parser::parse;
use ratex_svg::{render_to_svg, SvgOptions};

fn main() {
    let stack: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2 * 1024 * 1024);
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf).unwrap();
    let input = String::from_utf8_lossy(&buf).into_owned();

    let h = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let svg_opts = SvgOptions {
                font_size: 40.0,
                padding: 10.0,
                stroke_width: 1.5,
                embed_glyphs: true,
                font_dir: String::new(),
            };
            match parse(&input) {
                Err(e) => {
                    eprintln!("PARSE_ERR: {e}");
                    3
                }
                Ok(ast) => {
                    let lbox = layout(&ast, &LayoutOptions::default());
                    let dl = to_display_list(&lbox);
                    let svg = render_to_svg(&dl, &svg_opts);
                    eprintln!("OK len={}", svg.len());
                    0
                }
            }
        })
        .unwrap();
    match h.join() {
        Ok(code) => std::process::exit(code),
        Err(_) => {
            eprintln!("THREAD PANICKED (caught by join)");
            std::process::exit(4)
        }
    }
}
