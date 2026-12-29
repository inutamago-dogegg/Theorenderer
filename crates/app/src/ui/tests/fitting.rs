use super::*;
use theo_core::{Content, FIRST, Id as Object, Kind, Layer, Op, Value};

fn panel() -> Project {
    let mut editor = Editor::new(Project::new("案内".into(), 320, 180).unwrap());
    let mut ops = vec![];
    for (id, parent, name, word, x, y, size) in [
        (2, 0, "画面", "", 0., 0., 0.),
        (
            3,
            2,
            "枠",
            "┌　　　　　　　　┐\n\n\n\n└　　　　　　　　┘",
            10.,
            10.,
            16.,
        ),
        (4, 2, "題", "案内", 30., 32., 16.),
        (5, 2, "印", "●", 135., 30., 12.),
        (6, 2, "ボタン", "", 0., 0., 0.),
        (7, 6, "左のボタン", "［戻る］", 26., 80., 12.),
        (8, 6, "中央のボタン", "［開く］", 70., 80., 12.),
        (9, 6, "右のボタン", "［進む］", 114., 80., 12.),
    ] {
        let content = if word.is_empty() {
            Content::Folder
        } else {
            Content::Text
        };
        let mut l = Layer::screen(id, FIRST, name.into(), content);
        if parent != 0 {
            l.parent = Some(Object(Kind::Layer, parent));
        }
        if !word.is_empty() {
            l.values.insert("text".into(), Value::Text(word.into()));
            for (key, v) in [("position.x", x), ("position.y", y), ("size", size)] {
                l.values.insert(key.into(), Value::Number(v));
            }
        }
        ops.push(Op::Layer(Box::new(l), ops.len() + 1));
    }
    editor.manual(ops).unwrap();
    editor.workspace().selected = 6;
    editor.project().clone()
}

#[test]
fn portrait_reveals_a_long_title_before_exporting_the_corrected_picture() {
    let path = root();
    let dir = path.join("案内");
    storage::Writer::new(dir.clone())
        .submit(&panel(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.as_ref().is_some_and(|d| !d.refresh));
    click(&mut h, "横");
    let original = doc(&h).editor.project().clone();
    let layout = original.screen_layout().unwrap().unwrap();
    let layer = |n| Object(Kind::Layer, n);
    let row = layout.solve(layout.canvas, &Default::default()).unwrap();
    assert_eq!(row.rects[&layer(8)].at[0], row.rects[&layer(7)].at[0] + 48.);
    click(&mut h, "320 × 180");
    click(&mut h, "縦長");
    assert!(doc(&h).editor.project().same_art(&original));
    let (w, hgt) = doc(&h).fitting.size().unwrap();
    assert!(w < hgt);
    let title = layer(4);
    let change = |h: &mut H, text: &str| {
        let d = h.state_mut().doc.as_mut().unwrap();
        d.apply_ops(vec![Op::Set(title.at("text"), Value::Text(text.into()))]);
        wait(h, |s| !s.doc.as_ref().unwrap().refresh);
    };
    let overflow = |h: &H| {
        let p = doc(h).editor.project();
        let mut cache = theo_core::Cache::default();
        let f = theo_core::evaluate(p, FIRST, 0.0.into(), &mut cache).unwrap();
        layout
            .preview(p, f, [w as f64, hgt as f64])
            .unwrap()
            .overflow
            .contains(&title)
    };
    change(&mut h, "次の場所への案内");
    assert!(overflow(&h));
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/fitting");
    fs::create_dir_all(&out).unwrap();
    for (width, height) in [(1280, 800), (860, 600)] {
        h.set_size(vec2(width as f32, height as f32));
        h.hover_at(pos2(4., 4.));
        h.step();
        wait(&mut h, |s| !s.doc.as_ref().unwrap().refresh);
        let button = h.get_by_label("縦").rect();
        assert!(
            Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32))
                .contains_rect(button)
        );
        drain(&h);
        h.render()
            .unwrap()
            .save(out.join(format!("{width}x{height}.png")))
            .unwrap();
    }
    change(&mut h, "次へ");
    assert!(!overflow(&h));
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).fitting.size(), None);
    assert_eq!(doc(&h).editor.project().size(), (320, 180));
    h.set_size(vec2(1280., 800.));
    h.run_steps(5);
    click(&mut h, "書き出す");
    h.run_steps(5);
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let bytes = fs::read(
        dir.join("書き出し/作品-001")
            .join(format!("{}.png", doc(&h).editor.project().name)),
    )
    .unwrap();
    assert_eq!(&bytes[16..24], &[0, 0, 1, 64, 0, 0, 0, 180]);
}
