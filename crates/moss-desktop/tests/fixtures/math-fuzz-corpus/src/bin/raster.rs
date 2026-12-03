use resvg::tiny_skia;
use resvg::usvg;

fn main() {
    let scale: f32 = 3.0;
    for arg in std::env::args().skip(1) {
        let data = std::fs::read(&arg).unwrap();
        let tree = match usvg::Tree::from_data(&data, &usvg::Options::default()) {
            Ok(t) => t,
            Err(e) => {
                println!("{arg}: SVG PARSE FAILED: {e}");
                continue;
            }
        };
        let size = tree.size();
        let (w, h) = (
            (size.width() * scale).ceil() as u32,
            (size.height() * scale).ceil() as u32,
        );
        let mut pm = tiny_skia::Pixmap::new(w.max(1), h.max(1)).unwrap();
        pm.fill(tiny_skia::Color::WHITE);
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pm.as_mut(),
        );
        let out = arg.replace(".svg", ".png");
        pm.save_png(&out).unwrap();
        // how much ink? catches "rendered blank"
        let ink = pm
            .pixels()
            .iter()
            .filter(|p| p.red() < 200 || p.green() < 200 || p.blue() < 200)
            .count();
        println!(
            "{out}  {w}x{h}  ink={ink}px ({:.2}%)",
            100.0 * ink as f64 / (w * h) as f64
        );
    }
}
