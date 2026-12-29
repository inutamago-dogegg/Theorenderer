use super::*;
use theo_core::{Content, Kind};

fn drop_svg(h: &mut H, source: &str) {
    let path = doc(h).path.with_file_name("印.svg");
    fs::write(&path, source).unwrap();
    let center = doc(h).rect.center();
    h.hover_at(center);
    h.step();
    h.input_mut()
        .dropped_files
        .push(Arc::new(incoming::Pasted(path.clone())));
    h.step();
    wait(h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    fs::remove_file(path).unwrap();
}
fn png(p: &Project) -> image::RgbaImage {
    image::load_from_memory(&render::png(p, 0.).unwrap())
        .unwrap()
        .into_rgba8()
}

#[test]
fn svg_crest_edit_one_corner_and_export_copy() {
    let mut h = ready();
    let crest = r##"<svg xmlns="http://www.w3.org/2000/svg" width="160" height="120">
 <g transform="translate(10 10)">
 <path fill="#1652cf" d="M0 0H140V60 Q70 108 0 60Z"/>
 <path fill="#ec3620" fill-rule="evenodd" stroke="#ec3620" stroke-width="2" d="M20 15H120V65H20Z M55 30H85V50H55Z"/>
 </g></svg>"##;
    drop_svg(&mut h, crest);
    let p = doc(&h).editor.project();
    assert!(
        matches!(p.layers()[0].content, Content::Vector(_)),
        "{}",
        doc(&h).error
    );
    let renderer = render::Renderer::new().unwrap();
    let before = image::RgbaImage::from_raw(320, 200, renderer.frame(p, 0.).unwrap()).unwrap();
    assert_eq!(before.get_pixel(118, 72).0, [236, 54, 32, 255]);
    assert_eq!(before.get_pixel(160, 90).0, [22, 82, 207, 255]);
    // 穴の縁だけ線を変えても、下の青が見えたままになる。
    let Content::Vector(mut lines) = p.layers()[0].content.clone() else {
        unreachable!()
    };
    lines.last_mut().unwrap().ink.color = [255, 220, 0, 255];
    let hole = 90 * 320 + 160;
    let picture = theo_core::drawing::raster(&lines, 320, 200);
    assert_eq!(picture[hole], [22, 82, 207, 255]);
    lines.last_mut().unwrap().points[0].width = 5.;
    let picture = theo_core::drawing::raster(&lines, 320, 200);
    assert_eq!(picture[hole], [22, 82, 207, 255]);
    assert_eq!(picture[72 * 320 + 118], [236, 54, 32, 255]);
    let z = p.workspace.zoom;
    let from = vec2(-50., -35.) * z;
    drawing::drag(&mut h, from, from);
    drawing::drag(&mut h, from, vec2(-25., -10.) * z);
    let expected = image::RgbaImage::from_raw(
        320,
        200,
        renderer.frame(doc(&h).editor.project(), 0.).unwrap(),
    )
    .unwrap();
    assert_eq!(expected.get_pixel(118, 72).0, [22, 82, 207, 255]);
    assert_eq!(expected.get_pixel(200, 80).0, [236, 54, 32, 255]);
    drawing::save_for_reopen(&mut h);
    let original = doc(&h).path.clone();
    click(&mut h, "試験");
    click(&mut h, "同じ場所に作品を複製");
    wait(&mut h, |s| s.doc.is_none() && s.recent.len() == 2);
    for path in [&original, &h.state().recent[0].path] {
        let p = storage::open(path).unwrap();
        let id = p.items(Kind::Asset).next().unwrap().id;
        let file = p.asset_file(id).unwrap();
        assert!(file.path().starts_with(path));
        assert_eq!(fs::read(file.path()).unwrap(), crest.as_bytes());
        assert!(png(&p) == expected);
    }
}

#[test]
fn svg_text_and_shape_are_one_picture_and_undo_together() {
    let mut h = ready();
    let blank = png(doc(&h).editor.project());
    drop_svg(
        &mut h,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><rect width="30" height="80" fill="red"/><text x="42" y="58" font-size="48">山</text></svg>"#,
    );
    let p = doc(&h).editor.project();
    assert_eq!(p.layers().len(), 1);
    assert_eq!(p.layers()[0].content, Content::Image, "{}", doc(&h).error);
    let img = png(p);
    assert!(
        h.get_by_label("文字を含むため、一枚の絵にしました。")
            .rect()
            .is_positive()
    );
    assert_eq!(img.get_pixel(110, 90).0, [255, 0, 0, 255]);
    assert!(
        img.enumerate_pixels()
            .any(|(x, _, c)| x > 140 && c[0] < 80 && c[3] > 200)
    );
    ctrl(&mut h, Key::Z);
    let p = doc(&h).editor.project();
    assert!(png(p) == blank);
    assert_eq!(p.items(Kind::Asset).count(), 0);
}

#[test]
fn svg_letter_missing_from_the_font_is_reported() {
    let mut h = ready();
    drop_svg(
        &mut h,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80"><text x="2" y="58" font-size="48">山𓀀</text></svg>"#,
    );
    h.get_by_label_contains("書体にない字が欠けています");
}

#[test]
fn svg_external_picture_leaves_the_canvas_and_history_alone() {
    let mut h = ready();
    stroke(&mut h);
    let p = doc(&h).editor.project();
    let before = png(p);
    let revision = p.revision;
    drop_svg(
        &mut h,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="60"><rect width="60" height="60"/><image href="outside.png"/></svg>"#,
    );
    let d = doc(&h);
    assert!(d.error.contains("外部"), "{}", d.error);
    assert_eq!(d.editor.project().revision, revision);
    assert!(png(d.editor.project()) == before);
}
