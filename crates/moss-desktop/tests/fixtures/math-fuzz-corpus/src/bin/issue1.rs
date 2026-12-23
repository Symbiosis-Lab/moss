use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_parser::parser::parse;
use ratex_svg::{render_to_svg, SvgOptions};

fn main() {
    // "a" followed by 4200 combining acute accents (U+0301)
    let input = format!("a{}", "\u{0301}".repeat(4200));
    let nodes = parse(&input).expect("parse should succeed or return Err");
    let lb = layout(&nodes, &LayoutOptions::default()); // <- aborts here
    let dl = to_display_list(&lb);
    let svg = render_to_svg(&dl, &SvgOptions::default());
    println!("OK len={}", svg.len());
}
