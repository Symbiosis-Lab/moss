use ratex_layout::{layout, to_display_list, LayoutOptions};
use ratex_parser::parser::parse;
use ratex_svg::{render_to_svg, SvgOptions};

fn render(input: &str) -> String {
    let nodes = parse(input).expect("parse");
    let lb = layout(&nodes, &LayoutOptions::default());
    let dl = to_display_list(&lb);
    render_to_svg(&dl, &SvgOptions::default())
}

fn main() {
    let n = 300;
    let input = format!("{}y{}", r"\frac{x}{".repeat(n), "}".repeat(n));

    // Same input, two stack sizes:
    let ok = std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024) // 8 MiB: renders fine
        .spawn({ let i = input.clone(); move || render(&i).len() })
        .unwrap().join().unwrap();
    println!("8 MiB stack: OK, svg len={ok}");

    let _ = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024) // 2 MiB (Rust default for spawned threads): aborts
        .spawn(move || render(&input).len())
        .unwrap().join(); // <- process dies before join returns
    println!("2 MiB stack: unreachable");
}
