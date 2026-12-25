use std::time::Instant;
use theo_core::{Editor, Project};
fn main() {
    let renderer = render::Renderer::new().unwrap();
    println!("{}", renderer.name());
    for (w, h) in [(1920, 1080), (3840, 2160)] {
        for diameter in [12., 200.] {
            let mut e = Editor::new(Project::new("計測".into(), w, h).unwrap());
            e.workspace().brush.diameter = diameter;
            let mut times = vec![];
            for i in 0..43 {
                let y = 200. + i as f32 * 8.;
                let start = Instant::now();
                e.begin([200., y]).unwrap();
                e.line([232., y]).unwrap();
                e.finish(false);
                let pending = renderer.submit(e.project(), 0.).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1000.;
                if i >= 3 {
                    times.push(elapsed)
                }
                drop(pending);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{w}x{h} {diameter}px median={:.3}ms p95={:.3}ms",
                (times[19] + times[20]) / 2.,
                times[37]
            );
        }
    }
}
