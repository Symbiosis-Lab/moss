// Dump the raw SVG for a given input to stdout (for viewBox inspection).
use std::io::Read;
use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_parser::parser::parse;
use ratex_svg::{render_to_svg, SvgOptions};

fn main() {
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf).unwrap();
    let input = String::from_utf8_lossy(&buf).into_owned();
    let svg_opts = SvgOptions {
        font_size: 40.0,
        padding: 10.0,
        stroke_width: 1.5,
        embed_glyphs: true,
        font_dir: String::new(),
    };
    let nodes = parse(&input).expect("parse");
    let lb = layout(&nodes, &LayoutOptions::default());
    let dl = to_display_list(&lb);
    let svg = render_to_svg(&dl, &svg_opts);
    println!("{svg}");
}
