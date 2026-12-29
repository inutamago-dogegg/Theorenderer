use super::*;

fn reopen(mut h: H) -> H {
    drawing::save_for_reopen(&mut h);
    let path = doc(&h).path.clone();
    drop(h);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
    });
    h
}

#[test]
fn centered_mark_faces_the_other_way_in_saved_png() {
    let mut h = ready();
    let editor = &mut h.state_mut().doc.as_mut().unwrap().editor;
    editor.workspace().brush.color = [210, 20, 40];
    editor.workspace().brush.diameter = 8.;
    editor.begin([40., 80.]).unwrap();
    editor.line([40., 120.]).unwrap();
    editor.line([80., 120.]).unwrap();
    editor.finish(false);
    h.state_mut().doc.as_mut().unwrap().changed();
    command(&mut h, "左右の中央にそろえる");
    command(&mut h, "左右を反転");
    let h = reopen(h);
    let p = doc(&h).editor.project();
    let png = image::load_from_memory(&render::png(p, 0.).unwrap())
        .unwrap()
        .into_rgba8();
    let red = |x, y| {
        let c = png.get_pixel(x, y);
        c[0] > 150 && c[1] < 100 && c[3] > 150
    };
    assert!(red(180, 90) && red(142, 120));
    assert!(!red(140, 90) && !red(40, 90));
    assert_ne!(p.layers()[0].pixel(40, 90)[3], 0);
}

#[test]
fn guides_reopen_over_the_picture_and_stay_out_of_png() {
    let mut h = ready();
    stroke(&mut h);
    let before = render::png(doc(&h).editor.project(), 0.).unwrap();
    click(&mut h, "表示を変える");
    for label in ["三分割", "画面の端の余白", "升目"] {
        if h.query_by_label(label).is_none() {
            click(&mut h, "表示を変える")
        }
        click(&mut h, label);
    }
    let h = reopen(h);
    let d = doc(&h);
    let lines: Vec<_> = d.state.compare.view.guides.lines(300.).collect();
    for x in [15., 16., 100., 200., 285.] {
        assert!(lines.iter().any(|t| (*t - x).abs() < 0.001))
    }
    assert_eq!(render::png(d.editor.project(), 0.).unwrap(), before);
}

#[test]
fn a_drawing_moves_under_the_pointer_and_one_undo_returns_it() {
    let mut h = ready();
    let editor = &mut h.state_mut().doc.as_mut().unwrap().editor;
    editor.workspace().brush.diameter = 20.;
    editor.begin([150., 100.]).unwrap();
    editor.finish(false);
    h.state_mut().doc.as_mut().unwrap().changed();
    click(&mut h, "選択");
    h.run_steps(3);
    let d = doc(&h);
    let zoom = d.editor.project().workspace.zoom;
    let from = d.rect.center() + (vec2(150., 100.) - vec2(160., 100.)) * zoom;
    let to = from + vec2(43., 27.) * zoom;
    h.event(eframe::egui::Event::PointerMoved(from));
    h.event(eframe::egui::Event::PointerButton {
        pos: from,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    });
    h.run_steps(2);
    h.event(eframe::egui::Event::PointerMoved(to));
    h.run_steps(2);
    let seen = |d: &Doc| render::png(d.displayed(), 0.).unwrap();
    let old = render::png(doc(&h).editor.project(), 0.).unwrap();
    let moving = seen(doc(&h));
    assert!(moving != old);
    h.event(eframe::egui::Event::PointerButton {
        pos: to,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    });
    h.run_steps(3);
    assert!(render::png(doc(&h).editor.project(), 0.).unwrap() == moving);
    ctrl(&mut h, Key::Z);
    assert!(render::png(doc(&h).editor.project(), 0.).unwrap() == old);
}
