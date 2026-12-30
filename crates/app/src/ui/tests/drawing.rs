use super::*;
use theo_core::{Content, Value};
pub(super) fn drag(h: &mut H, a: Vec2, b: Vec2) {
    let c = doc(h).rect.center();
    h.hover_at(c + a);
    h.step();
    h.drag_at(c + a);
    h.step();
    h.hover_at(c + b);
    h.step();
    h.drop_at(c + b);
    h.run_steps(4);
}
fn count(h: &H) -> usize {
    let d = doc(h);
    let layer = &d.editor.project().layers()[d.selected_index()];
    let Content::Vector(lines) = &layer.content else {
        panic!("{} {:?}", d.error, layer.content)
    };
    lines.len()
}
#[test]
fn toolbar_changes_selected_outline_without_changing_next_brush() {
    let mut h = ready();
    key(&mut h, Key::O);
    drag(&mut h, vec2(-24., -24.), vec2(24., 24.));
    aligned_numbers(&h, &["幅", "高さ"]);
    let width = |h: &H| {
        let Content::Vector(lines) = &doc(h).editor.project().layers()[0].content else {
            panic!()
        };
        lines[0].points[0].width
    };
    let before = width(&h);
    let brush = doc(&h).editor.project().workspace.brush.diameter;
    let color = h.get_by_label("線の色").rect();
    let field = h.get_by_label("線幅").rect();
    assert!(field.y_range().contains(color.center().y));
    assert!(color.right() <= field.left());
    assert!(field.right() <= h.get_by_label("選択を解除").rect().left());
    let start = field.center() - doc(&h).rect.center();
    drag(&mut h, start, start + vec2(15., 0.));
    assert!(width(&h) > before);
    assert_eq!(doc(&h).editor.project().workspace.brush.diameter, brush);
}

#[test]
fn selected_line_color_can_be_tried_twice_and_undone_once() {
    let mut h = ready();
    key(&mut h, Key::O);
    drag(&mut h, vec2(-24., -24.), vec2(24., 24.));
    let ink = |h: &H| {
        let Content::Vector(lines) = &doc(h).editor.project().layers()[0].content else {
            panic!()
        };
        lines[0].ink.color
    };
    let original = ink(&h);
    let existing: Vec<_> = h.query_all_by_label("色相環").map(|n| n.rect()).collect();
    for finish in [Key::Escape, Key::Enter] {
        click(&mut h, "線の色");
        let ring = h
            .query_all_by_label("色相環")
            .map(|n| n.rect())
            .find(|r| !existing.contains(r))
            .unwrap();
        assert!(h.query_by_label("Click to copy color values").is_none());
        for side in [-1., 1.] {
            let start =
                ring.center() + vec2(side * ring.width() * 0.15, 0.) - doc(&h).rect.center();
            drag(&mut h, start, start + vec2(0., 6.));
            assert_ne!(ink(&h), original);
        }
        key(&mut h, finish);
        assert_eq!(h.query_all_by_label("色相環").count(), existing.len());
        if finish == Key::Enter {
            assert_ne!(ink(&h), original);
            ctrl(&mut h, Key::Z);
        }
        assert_eq!(ink(&h), original);
    }
}

#[test]
fn first_circle_uses_the_only_row_and_undo_restores_the_blank() {
    let mut h = ready();
    let blank = doc(&h).editor.project().layers().to_vec();
    key(&mut h, Key::O);
    drag(&mut h, vec2(-24., -24.), vec2(24., 24.));
    let drawn = doc(&h).editor.project().layers().to_vec();
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].name, blank[0].name);
    assert_eq!(count(&h), 1);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers(), blank.as_slice());
    ctrl(&mut h, Key::Y);
    assert_eq!(doc(&h).editor.project().layers(), drawn.as_slice());
}

#[test]
fn drawing_above_an_animated_blank_keeps_its_key() {
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.edit(theo_core::Edit::Key(0., 0.5)).unwrap();
    let blank = d.editor.project().layers()[0].clone();
    key(&mut h, Key::O);
    drag(&mut h, vec2(-24., -24.), vec2(24., 24.));
    let p = doc(&h).editor.project();
    assert_eq!(p.layers().len(), 2);
    assert_eq!(p.layers()[0], blank);
    assert_eq!(p.keys(&blank.uid().at("opacity")).len(), 1);
    assert_eq!(count(&h), 1);
}

#[test]
fn leaving_mid_rectangle_keeps_the_shape_and_one_undo_removes_it() {
    let mut h = ready();
    key(&mut h, Key::R);
    let c = doc(&h).rect.center();
    h.hover_at(c);
    h.step();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(40., 40.));
    h.step();
    h.state_mut().doc.as_mut().unwrap().visit("compare");
    assert_eq!(count(&h), 1);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.history(true);
    assert_eq!(d.editor.project().layers().len(), 1);
}

#[test]
fn reopening_a_caption_draft_does_not_place_it_until_requested() {
    let mut h = ready();
    let path = doc(&h).path.clone();
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "文字を重ねる");
    h.event(Event::Text("夕空".into()));
    h.step();
    h.state_mut().leave(Exit::Quit);
    wait(&mut h, |s| s.quit);
    drop(h);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    h.step();
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "文字を重ねる");
    click(&mut h, "文字を置く");
    assert_eq!(
        doc(&h).editor.project().layers()[1].values["text"],
        Value::Text("夕空".into())
    );
}

#[test]
fn a_finished_job_does_not_replace_a_line_being_drawn() {
    use theo_core::Op;
    let mut h = ready();
    stroke(&mut h);
    key(&mut h, Key::L);
    let c = doc(&h).rect.center();
    h.hover_at(c);
    h.step();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(55., 0.));
    h.step();
    let d = h.state_mut().doc.as_mut().unwrap();
    let id = d.editor.project().layers()[0].uid();
    d.start_job("名前を変更", move |_| {
        Ok(vec![Op::Set(id.at("name"), Value::Text("背景".into()))])
    });
    h.drop_at(c + vec2(55., 0.));
    wait(&mut h, |s| s.doc.as_ref().unwrap().jobs.is_empty());
    assert_eq!(doc(&h).editor.project().layers()[0].name, "背景");
    assert_eq!(count(&h), 1);
}

#[test]
fn brush_on_an_empty_vector_row_undoes_in_one_step() {
    let mut h = ready();
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "＋ 線と形のレイヤー");
    let blank = doc(&h).editor.project().layers().to_vec();
    assert_eq!(count(&h), 0);
    stroke(&mut h);
    let drawn = doc(&h).editor.project().layers().to_vec();
    assert_eq!(drawn.len(), blank.len());
    assert!(!drawn.last().unwrap().tiles().is_empty());
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers(), blank.as_slice());
    ctrl(&mut h, Key::Y);
    assert_eq!(doc(&h).editor.project().layers(), drawn.as_slice());
}

#[test]
fn drawing_cancel_and_edit() {
    let mut h = ready();
    key(&mut h, Key::R);
    let c = doc(&h).rect.center();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(40., 40.));
    h.step();
    key(&mut h, Key::Escape);
    h.drop_at(c + vec2(40., 40.));
    h.run_steps(3);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    drag(&mut h, vec2(-50., -40.), vec2(50., 40.));
    assert_eq!(count(&h), 1);
    key(&mut h, Key::V);
    let before = doc(&h).editor.project().layers()[0].content.clone();
    drag(&mut h, vec2(-48., -40.), vec2(-48., -40.));
    assert_eq!(doc(&h).editor.project().layers()[0].content, before);
    drag(&mut h, vec2(-50., -40.), vec2(-30., -20.));
    assert_ne!(doc(&h).editor.project().layers()[0].content, before);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].content, before);
}
#[test]
fn drawing_sample_and_release_with_alt() {
    let mut h = ready();
    key(&mut h, Key::L);
    let c = doc(&h).rect.center();
    let color = doc(&h).editor.project().workspace.brush.color;
    h.hover_at(c);
    h.step();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(60., 0.));
    h.step();
    h.event(Event::ModifiersChanged(Modifiers::ALT));
    h.event(Event::PointerButton {
        pos: c + vec2(60., 0.),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::ALT,
    });
    h.run_steps(2);
    assert_eq!(count(&h), 1);
    p0::sample_at(&mut h, c + vec2(0., 40.));
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [255; 3]);
    p0::sample_at(&mut h, c + vec2(30., 0.));
    assert_eq!(doc(&h).editor.project().workspace.brush.color, color);
}
#[test]
fn add_light_from_layer_types_and_undo_once() {
    let mut h = ready();
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "加算のレイヤーを追加");
    let p = doc(&h).editor.project();
    assert_eq!(p.layers().len(), 2);
    assert_eq!(p.layers()[1].blend, theo_core::Blend::Add);
    assert_eq!(p.workspace.selected, p.layers()[1].id);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
}

#[test]
fn search_can_add_a_layer_folder() {
    let mut h = ready();
    ctrl(&mut h, Key::K);
    h.event(Event::Text("新しいフォルダ".into()));
    h.step();
    key(&mut h, Key::Enter);
    assert!(
        doc(&h)
            .editor
            .project()
            .layers()
            .iter()
            .any(|layer| layer.content == theo_core::Content::Folder)
    );
}

#[test]
fn narrow_layer_actions_fit_one_row() {
    let mut h = ready();
    h.set_size(vec2(1280., 800.) / 1.5);
    h.run_steps(5);
    assert!(
        h.get_by_label("重ね方・グループ　通常")
            .rect()
            .is_positive()
    );
    click(&mut h, "追加するレイヤーを選ぶ");
    assert!(h.get_by_label("画像を配置").rect().is_positive());
    h.key_press(Key::Escape);
    h.run_steps(2);
    let add = h.get_by_label("追加するレイヤーを選ぶ").rect();
    let more = h.get_by_label("選択したレイヤーを編集").rect();
    let mut right = 0.;
    for name in [
        "新しいレイヤー",
        "追加するレイヤーを選ぶ",
        "新しいフォルダ",
        "下のレイヤーで切り抜く",
        "マスク",
        "選んだレイヤーを複製",
        "選んだレイヤーを削除",
        "選択したレイヤーを編集",
    ] {
        let r = h.get_by_label(name).rect();
        assert!(
            r.left() >= right
                && r.right() <= h.ctx.content_rect().right()
                && add.y_range().contains(r.center().y),
            "{name} {r:?}"
        );
        right = r.right();
    }
    assert!(add.y_range().contains(more.center().y));
    assert!(add.right() <= more.left());
    click(&mut h, "選択したレイヤーを編集");
    for name in ["複製", "一緒に直す複製"] {
        assert!(h.get_by_label(name).rect().is_positive());
    }
    click(&mut h, "一緒に直す複製");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
}
#[test]
fn drawing_linked_grid_undo() {
    let mut h = ready();
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "一緒に直す複製");
    key(&mut h, Key::P);
    stroke(&mut h);
    let layers = doc(&h).editor.project().layers();
    assert!(!layers[0].tiles().is_empty());
    assert_eq!(layers[0].tiles(), layers[1].tiles());
    ctrl(&mut h, Key::Z);
    assert!(
        doc(&h)
            .editor
            .project()
            .layers()
            .iter()
            .all(|l| l.tiles().is_empty())
    );
}
#[test]
fn drawing_workflow() {
    let mut h = ready();
    key(&mut h, Key::P);
    stroke(&mut h);
    key(&mut h, Key::R);
    drag(&mut h, vec2(-60., -48.), vec2(60., 48.));
    assert_eq!(count(&h), 1);
    key(&mut h, Key::O);
    drag(&mut h, vec2(-25., -25.), vec2(25., 25.));
    assert_eq!(count(&h), 2);
    click(&mut h, "くり抜く");
    key(&mut h, Key::L);
    stroke(&mut h);
    assert_eq!(count(&h), 3);
    key(&mut h, Key::E);
    stroke(&mut h);
    assert_eq!(count(&h), 2);
    ctrl(&mut h, Key::Z);
    assert_eq!(count(&h), 3);
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "一緒に直す複製");
    key(&mut h, Key::C);
    stroke(&mut h);
    assert_eq!(count(&h), 4);
    assert_eq!(
        doc(&h).editor.project().layers()[1].content,
        doc(&h).editor.project().layers()[2].content
    );
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "切り離す");
    key(&mut h, Key::B);
    stroke(&mut h);
    assert_eq!(count(&h), 5);
    assert_ne!(
        doc(&h).editor.project().layers()[1].content,
        doc(&h).editor.project().layers()[2].content
    );
    idle(&mut h);
    let path = doc(&h).path.clone();
    let copy = doc(&h).editor.project().layers()[2].content.clone();
    drop(h);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    h.run_steps(6);
    assert_eq!(doc(&h).editor.project().layers()[2].content, copy);
}
fn drawing_screen(ui: &mut Ui, studio: &mut Studio) {
    if let Some(doc) = &mut studio.doc {
        doc.saved_at = date();
    }
    studio_ui(ui, studio);
}

fn drawing_output() -> PathBuf {
    env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/drawing")
        })
}

#[test]
fn drawing_images() {
    let dir = drawing_output();
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(900., 650.))] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut e = Editor::new(Project::new("水辺の灯り".into(), 480, 320).unwrap());
        for (x, y, width, color) in [
            (240., 160., 600., [34, 59, 75]),
            (240., 300., 250., [46, 94, 107]),
            (295., 112., 98., [247, 181, 101]),
        ] {
            e.workspace().brush.color = color;
            e.workspace().brush.diameter = width;
            e.begin([x, y]).unwrap();
            e.finish(false);
        }
        e.workspace().brush.diameter = 5.;
        e.workspace().brush.color = [252, 213, 147];
        let folder = path.join("水辺の灯り");
        storage::Writer::new(folder.clone())
            .submit(e.project(), Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(drawing_screen, app);
        h.run_steps(6);
        for (tool, a, b) in [
            (Key::R, [-130., -90.], [130., 95.]),
            (Key::L, [-130., 35.], [130., 35.]),
            (Key::C, [-100., 72.], [88., 46.]),
        ] {
            key(&mut h, tool);
            drag(&mut h, a.into(), b.into());
        }
        assert_eq!(count(&h), 3);
        let shot_size = if name == "normal" {
            size
        } else {
            vec2(860., 600.)
        };
        h.set_size(shot_size);
        h.hover_at(Pos2::ZERO);
        h.step();
        idle(&mut h);
        let ink = h.get_by_label("線の色").rect();
        let field = h.get_by_label("線幅").rect();
        let end = h.get_by_label("選択を解除").rect();
        let bounds = Rect::from_min_size(Pos2::ZERO, shot_size);
        assert!(bounds.contains_rect(ink.union(field).union(end)));
        assert!(ink.right() <= field.left() && field.right() <= end.left());
        assert!(field.y_range().contains(ink.center().y));
        drain(&h);
        h.render()
            .unwrap()
            .save(root().join(format!("line-{name}.png")))
            .unwrap();
        h.set_size(size);
        h.step();
        key(&mut h, Key::Q);
        drag(&mut h, vec2(-100., -65.), vec2(115., 65.));
        idle(&mut h);
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("region-{name}.png")))
            .unwrap();
        click(&mut h, "選択解除");
        key(&mut h, Key::V);
        idle(&mut h);
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
        key(&mut h, Key::B);
        click(&mut h, "筆を選ぶ");
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("brush-{name}.png")))
            .unwrap();
        click(&mut h, "筆を調整");
        h.run_steps(12);
        let pressure = doc(&h)
            .editor
            .project()
            .workspace
            .brush
            .media
            .ignore_pressure;
        click(&mut h, "筆圧を使う");
        assert_ne!(
            doc(&h)
                .editor
                .project()
                .workspace
                .brush
                .media
                .ignore_pressure,
            pressure
        );
        click(&mut h, "筆圧を使う");
        assert_eq!(
            doc(&h)
                .editor
                .project()
                .workspace
                .brush
                .media
                .ignore_pressure,
            pressure
        );
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("brush-detail-{name}.png")))
            .unwrap();
        click(&mut h, "筆を調整");
        h.run_steps(12);
        click(&mut h, "水彩");
        click(&mut h, "筆を選ぶ");
        h.get_by_label("筆の名前").click();
        h.step();
        h.event(Event::Text("夕暮れの水彩".into()));
        h.run_steps(3);
        click(&mut h, "別の名前で残す");
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("brush-saved-{name}.png")))
            .unwrap();
        click(&mut h, "色を選ぶ");
        h.run_steps(12);
        assert!(h.query_by_label("筆の名前").is_none());
        assert!(h.query_by_label("作品の色に追加").is_some());
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("color-{name}.png")))
            .unwrap();
    }
}

pub(super) fn save_for_reopen(h: &mut H) {
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    idle(h);
    let d = doc(h);
    assert!(!d.dirty && d.error.is_empty(), "{}", d.error);
}

// 手描きの文字帯の周りに、粒の輪郭と水面の反射を見比べる夜景を置く。
fn harbor(h: &mut H) {
    use std::sync::Arc;
    let d = h.state_mut().doc.as_mut().unwrap();
    let layer = &d.editor.project().layers()[1];
    let mut tiles = layer.tiles().clone();
    for y in 0..45_i32 {
        for x in 0..80_i32 {
            let dx = (x - 64).abs();
            let roof = 28 - (x * 7 / 29 * 11 % 6);
            let rgb = match (x, y) {
                (63..=65, 14) => [255, 225, 154],
                (_, 12..=13) if dx <= y - 11 => [218, 97, 72],
                (_, 15 | 20..=22) if dx <= 2 => [207, 89, 69],
                (_, 16..=29) if dx <= 1 + (y - 16) / 6 => [219, 211, 180],
                (_, 30..=44) if dx <= 1 + y % 4 && y % 3 == 1 => [242, 166, 97],
                (_, 30..=44) if (x + y * 17) % 23 < 5 && y % 2 == 0 => [66, 139, 158],
                (_, 30..=44) => [19, 97 - y as u8, 129 - y as u8],
                (_, 28..=29) => [10, 28, 49],
                _ if !(22..=69).contains(&x) && y >= roof => {
                    if x % 3 == 1 && y % 3 == 0 {
                        [255, 184, 101]
                    } else {
                        [14, 32, 55]
                    }
                }
                (_, 0..=13) if (x * 37 + y * 61) % 103 == 0 => [176, 211, 221],
                (_, 0..=13) => [14, 29 + y as u8, 55 + y as u8],
                _ if (14..=16).contains(&y) => [21, 47, 74],
                _ => [24, 51, 78],
            };
            let tile = tiles
                .entry(x as u64 / 64)
                .or_insert_with(|| Arc::new(vec![[0; 4]; 4096]));
            let pixel = &mut Arc::make_mut(tile)[(y * 64 + x % 64) as usize];
            if pixel[3] == 0 || y >= 23 {
                *pixel = [rgb[0], rgb[1], rgb[2], 255];
            }
        }
    }
    let id = layer.uid();
    d.apply_ops(vec![theo_core::Op::PatchTiles(id, tiles)]);
    h.run_steps(4);
}

#[test]
fn drawing_dot_caption_flash_images() {
    use theo_core::Value;
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/drawing")
        });
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [
        ("flash", vec2(1280., 800.)),
        ("flash-narrow", vec2(900., 650.)),
    ] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut p = Project::new("夜の港".into(), 480, 270).unwrap();
        p.white = true;
        p.workspace.time = 1.;
        p.workspace.brush.color = [24, 51, 78];
        p.workspace.brush.opacity = 255;
        let folder = path.join("夜の港");
        storage::Writer::new(folder.clone())
            .submit(&p, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder.clone());
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(drawing_screen, app);
        h.run_steps(6);
        let capture = |h: &mut H, step: &str| {
            drain(h);
            h.render()
                .unwrap()
                .save(dir.join(format!("{name}-{step}.png")))
                .unwrap();
        };
        click(&mut h, "全体を表示");
        click(&mut h, "追加するレイヤーを選ぶ");
        click(&mut h, "ドット絵");
        capture(&mut h, "resolution");
        click(&mut h, "80 × 45 px");
        // 余白を含むパネル幅ではなく、作品の表示倍率で描画位置を決める。
        let scale = doc(&h).editor.project().workspace.zoom;
        for j in -5..=5 {
            let y = j as f32 * 6. * scale;
            drag(&mut h, vec2(-144. * scale, y), vec2(144. * scale, y));
        }
        let p = doc(&h).editor.project();
        assert_eq!(p.layers()[1].dot_size(p.size()), Some((80, 45)));
        assert!(!p.layers()[1].tiles().is_empty());
        assert_eq!(p.layers()[1].pixel(40, 22), [24, 51, 78, 255]);
        harbor(&mut h);
        click(&mut h, "色を補間");
        capture(&mut h, "smooth");
        assert_eq!(
            doc(&h).editor.project().layers()[1].values["filter"],
            Value::Text("linear".into())
        );
        click(&mut h, "ピクセルを保持");
        capture(&mut h, "sharp");
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [255, 218, 145];
        click(&mut h, "追加するレイヤーを選ぶ");
        click(&mut h, "文字を重ねる");
        h.event(Event::Text("夜の港".into()));
        h.run_steps(3);
        capture(&mut h, "caption");
        click(&mut h, "文字を置く");
        let p = doc(&h).editor.project();
        assert_eq!(p.layers()[2].values["text"], Value::Text("夜の港".into()));
        assert!(!p.layers()[2].tiles().is_empty());
        let caption = p.layers()[2].clone();
        let dots = p.layers()[1].clone();
        capture(&mut h, "title");
        click(&mut h, "文字を直す");
        h.event(Event::Text("灯".into()));
        h.run_steps(3);
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .selected = dots.id;
        h.run_steps(2);
        h.get_by_label("文字を更新");
        capture(&mut h, "edit");
        click(&mut h, "文字を更新");
        let p = doc(&h).editor.project();
        assert_ne!(p.layers()[2].tiles(), caption.tiles());
        assert_eq!(p.layers()[1], dots);
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().layers()[2], caption);
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .selected = caption.id;
        h.run_steps(2);
        click(&mut h, "追加するレイヤーを選ぶ");
        click(&mut h, "このコマだけ描く");
        let lamp = vec2(147., -48.);
        for ray in [
            vec2(44., 0.),
            vec2(0., 32.),
            vec2(14., 14.),
            vec2(14., -14.),
        ] {
            drag(&mut h, (lamp - ray) * scale, (lamp + ray) * scale);
        }
        let p = doc(&h).editor.project();
        let id = p.layers()[3].uid();
        assert!(!p.layer(id).unwrap().tiles().is_empty());
        let visible = |h: &H| {
            let p = doc(h).editor.project();
            p.screen_layers(p.workspace.time)
                .unwrap()
                .iter()
                .any(|(l, _)| l.uid() == id)
        };
        assert!(visible(&h));
        click(&mut h, "前のコマ");
        assert!(!visible(&h));
        capture(&mut h, "before");
        click(&mut h, "絵の先頭コマに戻る");
        assert!(visible(&h));
        click(&mut h, "次のコマ");
        assert!(!visible(&h));
        capture(&mut h, "after");
        let before = doc(&h).editor.project().layers().to_vec();
        stroke(&mut h);
        assert_eq!(doc(&h).editor.project().layers(), before.as_slice());
        assert_eq!(doc(&h).error, theo_core::Layer::OUTSIDE_CEL);
        capture(&mut h, "outside");
        click(&mut h, "絵の先頭コマに戻る");
        save_for_reopen(&mut h);
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
        let saved = storage::open(&folder).unwrap();
        assert_eq!(saved.layers(), doc(&h).editor.project().layers());
        assert!(saved.layer(id).unwrap().shown_at(1.));
        assert!(!saved.layer(id).unwrap().shown_at(31. / 30.));
    }
}

#[test]
fn drawing_canal_images() {
    use theo_core::{Kind, Value, drawing as geo};
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/drawing")
        });
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [
        ("canal", vec2(1280., 800.)),
        ("canal-narrow", vec2(860., 600.)),
    ] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(drawing_screen, app);
        h.run_steps(5);
        click(&mut h, "見本");
        click(&mut h, "潮見の水路");
        wait(&mut h, |s| s.doc.is_some());
        h.run_steps(5);
        click(&mut h, "追加するレイヤーを選ぶ");
        click(&mut h, "錆を描く");
        let scale = doc(&h).rect.width() / 1280.;
        let at = |x: f32, y: f32| vec2(x - 640., y - 360.) * scale;
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [195, 91, 47];
        drag(&mut h, at(743., 319.), at(803., 319.));
        drag(&mut h, at(790., 321.), at(790., 350.));
        let p = doc(&h).editor.project();
        let rust = &p.layers()[doc(&h).selected_index()];
        assert!(!rust.tiles().is_empty());
        let gate = geo::base(p, rust).uid();
        let rust = rust.uid();
        click(&mut h, "追加するレイヤーを選ぶ");
        click(&mut h, "番号を描く");
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [255, 239, 182];
        drag(&mut h, at(588., 350.), at(633., 350.));
        drag(&mut h, at(633., 350.), at(602., 399.));
        assert_eq!(count(&h), 2);
        scroll_click(&mut h, "部品の外にも描く");
        let p = doc(&h).editor.project();
        let number = p.layers()[doc(&h).selected_index()].uid();
        assert_eq!(
            p.read_value(&number.at("spill")).unwrap(),
            Value::Bool(true)
        );
        let ops = p
            .layers()
            .iter()
            .filter(|l| l.values.contains_key("mechanism"))
            .map(|l| theo_core::Op::Set(l.uid().at("opening"), Value::Number(68.)))
            .collect();
        h.state_mut().doc.as_mut().unwrap().apply_ops(ops);
        h.run_steps(5);
        save_for_reopen(&mut h);
        if name == "canal" {
            let area = doc(&h).layer_rows_rect;
            let visible = doc(&h)
                .editor
                .project()
                .layers()
                .iter()
                .filter(|l| {
                    h.query_all_by_label(l.name.as_str())
                        .any(|n| area.contains(n.rect().center()))
                })
                .count();
            assert!(visible >= 6, "一覧に見える層は{visible}行");
        }
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
        let folder = doc(&h).path.clone();
        drop(h);
        let p = storage::open(&folder).unwrap();
        for id in [number, rust] {
            let l = p.layer(id).unwrap();
            assert_eq!(geo::base(&p, l).uid(), gate);
            assert!((geo::pose(&p, l, None).screen([640., 400.])[1] - 277.6).abs() < 1e-6);
        }
        assert!(!p.layer(rust).unwrap().tiles().is_empty());
        assert!(matches!(&p.layer(number).unwrap().content,Content::Vector(v) if v.len()==2));
        let wheel = p.layers().iter().find(|l| l.name == "歯車").unwrap();
        let pose = geo::pose(&p, wheel, None);
        let a = [710., 216.];
        assert!(geo::len(geo::sub(pose.local(pose.screen(a)), a)) < 1e-8);
        assert_eq!(p.items(Kind::Paint).count(), 0);

        // 移動した歯車の上でも、筆先が回転前の同じ位置に戻る。
        let id = wheel.uid();
        let [x, y] = pose.screen(a);
        let mut editor = theo_core::Editor::new(p);
        editor
            .manual(vec![theo_core::Op::Set(
                id.at("motion.x"),
                Value::Number(12.),
            )])
            .unwrap();
        let p = editor.project();
        let local =
            crate::ui::motion::layer_point(p, p.layer(id).unwrap(), vec2(x as f32 + 12., y as f32));
        assert!(geo::len(geo::sub(local.map(f64::from), a)) < 0.001);
    }
}

#[test]
fn drawing_turn_replace_and_pin() {
    use theo_core::{FIRST, Id as Obj, Item, Kind, Layer, Op, Value};
    let path = root();
    let folder = path.join("球");
    let mut e = Editor::new(Project::new("球".into(), 320, 200).unwrap());
    let cam = Obj(Kind::Camera, 1);
    let ball = Obj(Kind::Object, 1);
    e.manual(vec![
        Op::Create(Item::new(cam, Some(FIRST)).with("position.z", Value::Number(4.))),
        Op::Set(FIRST.at("camera"), Value::Ref(Some(cam))),
        Op::Create(
            Item::new(ball, Some(FIRST))
                .with("shape", Value::Choice("sphere".into()))
                .with("size", Value::Vec3([2.; 3])),
        ),
        Op::Layer(
            Box::new(Layer::screen(2, FIRST, "球".into(), Content::Scene3D)),
            1,
        ),
    ])
    .unwrap();
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/drawing")
        });
    fs::create_dir_all(&dir).unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_step_dt(1. / 30.)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    let capture = |h: &mut H, name: &str| {
        let zoom = doc(h).editor.project().workspace.zoom;
        for (suffix, size) in [("", vec2(1280., 800.)), ("-narrow", vec2(900., 650.))] {
            h.set_size(size);
            h.run_steps(5);
            click(h, "全体を表示");
            drain(h);
            h.render()
                .unwrap()
                .save(dir.join(format!("{name}{suffix}.png")))
                .unwrap();
        }
        h.set_size(vec2(1280., 800.));
        h.run_steps(5);
        h.state_mut().doc.as_mut().unwrap().editor.workspace().zoom = zoom;
        h.run_steps(2);
    };
    h.state_mut().open(folder.clone());
    h.run_steps(6);
    assert_eq!(doc(&h).screen_id(), "scene");
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "立体に描く");
    assert_eq!(doc(&h).screen_id(), "canvas");
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    drag(&mut h, vec2(-5., 0.), vec2(5., 0.));
    let p = doc(&h).editor.project();
    let paint = p.items(Kind::Paint).next().unwrap();
    let ink = paint.link("layer").unwrap();
    let paint = paint.id;
    assert!(!p.layer(ink).unwrap().tiles().is_empty());
    capture(&mut h, "surface");
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "複製");
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let copy = p.layers()[d.selected_index()].uid();
    assert_ne!(ink, copy);
    assert!(
        p.items(Kind::Paint)
            .any(|i| i.link("layer") == Some(copy) && i.link("object") == Some(ball))
    );
    d.editor.edit(theo_core::Edit::Delete).unwrap();
    assert_eq!(d.editor.project().items(Kind::Paint).count(), 1);
    d.editor.undo();
    assert_eq!(d.editor.project().items(Kind::Paint).count(), 2);
    d.editor.redo();
    d.editor.workspace().selected = ink.1;
    d.apply_ops(vec![Op::Set(ball.at("rotation.y"), Value::Number(180.))]);
    h.run_steps(4);
    key(&mut h, Key::V);
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    assert_eq!(doc(&h).editor.project().items(Kind::Paint).count(), 1);
    key(&mut h, Key::B);
    drag(&mut h, Vec2::ZERO, vec2(5., 0.));
    let d = h.state_mut().doc.as_mut().unwrap();
    assert_eq!(d.editor.project().items(Kind::Paint).count(), 2);
    d.editor.workspace().selected = ink.1;
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .apply_ops(vec![Op::Set(ball.at("shape"), Value::Choice("box".into()))]);
    h.run_steps(4);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&paint.at("detached"))
            .unwrap(),
        Value::Bool(true)
    );
    capture(&mut h, "detached");
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "付け直す");
    capture(&mut h, "reattach");
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "目印を置く");
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    assert_eq!(count(&h), 1);
    drag(&mut h, vec2(18., -8.), vec2(18., 8.));
    assert_eq!(count(&h), 2);
    capture(&mut h, "pin");
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .apply_ops(vec![Op::Set(ball.at("rotation.y"), Value::Number(205.))]);
    capture(&mut h, "pin-turned");
    save_for_reopen(&mut h);
    drop(h);
    let p = storage::open(&folder).unwrap();
    assert_eq!(
        p.read_value(&paint.at("detached")).unwrap(),
        Value::Bool(false)
    );
    assert!(!p.layer(ink).unwrap().tiles().is_empty());
    assert!(
        p.items(Kind::Paint)
            .any(|i| i.link("object") == Some(ball) && i.values.contains_key("pin"))
    );
    let pin = p
        .items(Kind::Paint)
        .find(|i| i.values.contains_key("pin"))
        .unwrap();
    assert!(
        matches!(&p.layer(pin.link("layer").unwrap()).unwrap().content,
        Content::Vector(lines) if lines.len() == 2)
    );
}

#[test]
fn drawing_glb_without_uv() {
    use render::scene::surface;
    use theo_core::{Cache, Kind, Op, Value, evaluate};
    let mut h = ready();
    let file = root().join("三角.glb");
    fs::write(&file, triangle_glb()).unwrap();
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("scene"),
        incoming::Input::File(file),
        Pos2::ZERO
    ));
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| {
            d.editor
                .project()
                .items(Kind::Object)
                .any(|i| i.link("model").is_some())
        })
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let obj = p
        .items(Kind::Object)
        .find(|i| i.link("model").is_some())
        .unwrap()
        .id;
    let cam = p.item(p.selected_stage()).unwrap().link("camera").unwrap();
    let mut ops = vec![];
    for id in [cam, obj] {
        for axis in ["x", "y", "z"] {
            ops.push(Op::Set(
                id.at(&format!("rotation.{axis}")),
                Value::Number(0.),
            ));
            let pos = if id == cam {
                if axis == "z" { 3. } else { 0.25 }
            } else {
                0.
            };
            ops.push(Op::Set(
                id.at(&format!("position.{axis}")),
                Value::Number(pos),
            ));
        }
    }
    d.apply_ops(ops);
    let p = d.editor.project();
    let mut cache = Cache::default();
    let f = evaluate(p, p.selected_stage(), 0.0.into(), &mut cache).unwrap();
    let scene = surface::scene(p, f).unwrap();
    assert_eq!(scene.pick(0.5, 0.5), Some(obj));
    assert!(surface::pin(&scene, f, obj, p.size(), [160, 100]).is_some());
    let item = theo_core::Item::new(theo_core::Id(Kind::Paint, 1), Some(p.selected_stage()))
        .with("object", Value::Ref(Some(obj)))
        .with("view", surface::capture(&scene, f, obj).unwrap());
    let mut src = vec![[0; 4]; 320 * 200];
    src[32160] = [123, 86, 42, 255];
    let dst = surface::project(
        &render::Input {
            project: p,
            frame: f,
            draft: false,
            layer: None,
        },
        &item,
        &src,
    )
    .unwrap();
    assert_eq!(dst[32160], src[32160]);
}

#[test]
fn drawing_title_cancel_undo_and_leave() {
    let mut h = ready();
    let point = doc(&h).rect.center();
    let type_title = |h: &mut H| {
        key(h, Key::T);
        h.hover_at(point);
        h.step();
        h.drag_at(point);
        h.step();
        h.drop_at(point);
        h.run_steps(3);
        assert!(h.ctx.memory(|m| m.focused().is_some()));
        h.event(Event::Text("夕凪".into()));
        h.run_steps(2);
    };
    stroke(&mut h);
    type_title(&mut h);
    // 打ったばかりの題字は、Escで抜けても作品に残り、一度で取り消せる。
    key(&mut h, Key::Escape);
    assert!(
        doc(&h)
            .editor
            .project()
            .layers()
            .iter()
            .any(|l| l.values.get("text") == Some(&Value::Text("夕凪".into())))
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
    type_title(&mut h);
    ctrl(&mut h, Key::Enter);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    assert_eq!(
        doc(&h).editor.project().layers()[0].values["text"],
        Value::Text("夕凪".into())
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    type_title(&mut h);
    let folder = doc(&h).path.clone();
    ctrl(&mut h, Key::S);
    assert_eq!(doc(&h).editor.project().layers().len(), 1);
    h.state_mut().doc.as_mut().unwrap().flush(None);
    idle(&mut h);
    drop(h);
    let mut h = harness(folder.parent().unwrap());
    h.state_mut().open(folder);
    h.run_steps(6);
    assert_eq!(
        doc(&h).editor.project().layers()[0].values["text"],
        Value::Text("夕凪".into())
    );
}

#[test]
fn a_title_on_a_dark_picture_can_be_read_and_the_next_one_matches() {
    let path = root();
    let mut e = Editor::new(Project::new("夜".into(), 320, 200).unwrap());
    e.workspace().brush.color = [12, 14, 20];
    e.workspace().brush.diameter = 600.;
    e.begin([160., 100.]).unwrap();
    e.finish(false);
    e.workspace().brush.color = [0; 3];
    let mut app = Studio::new(path.join("config"), path.clone(), Some(p0::screen_state()));
    let folder = path.join("夜");
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    app.open(folder);
    let mut h = Harness::builder()
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(studio_ui, app);
    h.run_steps(6);
    let point = doc(&h).rect.center();
    let click = |h: &mut H, at: Pos2| {
        h.hover_at(at);
        h.step();
        h.drag_at(at);
        h.step();
        h.drop_at(at);
        h.run_steps(4);
    };
    let brush = |h: &mut H, c| {
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = c
    };
    let title = |h: &mut H, at: Pos2, text: &str| {
        key(h, Key::T);
        click(h, at);
        h.event(Event::Text(text.into()));
        h.run_steps(3);
        key(h, Key::Escape);
        h.run_steps(3);
        let p = doc(h).editor.project();
        p.layers()
            .iter()
            .find(|l| l.values.get("text") == Some(&Value::Text(text.into())))
            .unwrap()
            .clone()
    };
    let first = title(&mut h, point - vec2(60., 40.), "夕凪");
    assert_eq!(first.values["color"], Value::Color([1.; 4]));

    // 大きさを変えた後の文字は、同じ大きさから始まる。読める色はそのまま使う。
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .apply_ops(vec![theo_core::Op::Set(
            first.uid().at("size"),
            Value::Number(31.),
        )]);
    brush(&mut h, [230, 60, 40]);
    let next = title(&mut h, point + vec2(-60., 40.), "朝凪");
    assert_eq!(next.values["size"], Value::Number(31.));
    let [r, g, b] = [230., 60., 40.].map(|n| n / 255.);
    assert_eq!(next.values["color"], Value::Color([r, g, b, 1.]));
}

#[test]
fn drawing_pick_color_and_keep_palette() {
    let mut h = ready();
    stroke(&mut h);
    let original = doc(&h).editor.project().layers()[0].pixel(160, 100);
    assert_eq!(original, [0, 0, 0, 255]);
    key(&mut h, Key::I);
    let point = doc(&h).rect.center() + vec2(0., 50.);
    h.hover_at(point);
    h.step();
    h.drag_at(point);
    h.step();
    h.drop_at(point);
    h.run_steps(3);
    assert_eq!(doc(&h).editor.project().workspace.brush.color, [255; 3]);
    // 直前の一筆の保存に頼らず、追加した色が残ることを確かめる。
    idle(&mut h);
    click(&mut h, "色を選ぶ");
    click(&mut h, "作品の色に追加");
    assert_eq!(doc(&h).editor.project().workspace.palette, [[255; 3]]);
    idle(&mut h);
    let path = doc(&h).path.clone();
    drop(h);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    h.run_steps(6);
    let p = doc(&h).editor.project();
    assert_eq!(p.workspace.palette, [[255; 3]]);
    assert_eq!(p.layers()[0].pixel(160, 100), original);
}

#[test]
fn drawing_brush_reopen() {
    let mut h = ready();
    click(&mut h, "筆を選ぶ");
    click(&mut h, "水彩");
    stroke(&mut h);
    let brush = doc(&h).editor.project().workspace.brush.clone();
    assert!(brush.media.rim > 0.);
    let center = |h: &H| doc(h).editor.project().layers()[0].pixel(170, 100);
    let first = center(&h);
    assert!(first[3] > 0);
    click(&mut h, "筆を選ぶ");
    h.get_by_label("筆の名前").click();
    h.step();
    h.event(Event::Text("水辺の影".into()));
    h.run_steps(3);
    click(&mut h, "別の名前で残す");
    click(&mut h, "鉛筆");
    assert_ne!(doc(&h).editor.project().workspace.brush, brush);
    idle(&mut h);
    let path = doc(&h).path.clone();
    drop(h);
    let mut h = harness(path.parent().unwrap());
    h.state_mut().open(path);
    h.run_steps(6);
    click(&mut h, "筆を選ぶ");
    click(&mut h, "水辺の影");
    assert_eq!(doc(&h).editor.project().workspace.brush, brush);
    assert_eq!(center(&h), first);
    stroke(&mut h);
    assert_ne!(center(&h), first);
    ctrl(&mut h, Key::Z);
    assert_eq!(center(&h), first);
    assert_eq!(doc(&h).editor.project().workspace.brush, brush);
}

#[test]
fn drawing_brush_edges() {
    let dir = drawing_output();
    fs::create_dir_all(&dir).unwrap();
    let mut e = Editor::new(Project::new("線の縁".into(), 320, 180).unwrap());
    for i in 0..3 {
        let b = &mut e.workspace().brush;
        b.color = [31, 70, 101];
        b.opacity = 175;
        b.diameter = 24.;
        b.media.smooth = 0.85;
        b.media.start = 16.;
        b.media.end = 24.;
        b.media.rim = if i == 1 { 0.55 } else { 0. };
        b.media.bleed = if i == 1 { 0.12 } else { 0. };
        let y = 30. + i as f32 * 60.;
        e.begin([16., y]).unwrap();
        for (x, offset) in [
            (60., -12.),
            (134., 12.),
            (186., -12.),
            (245., 8.),
            (304., 0.),
        ] {
            e.line_pressure([x, y + offset], (i == 2).then_some(x / 304.))
                .unwrap();
        }
        e.finish(false);
    }
    let layer = &e.project().layers()[0];
    let mut pixels = Vec::with_capacity(1280 * 720 * 4);
    for y in 0..720 {
        for x in 0..1280 {
            pixels.extend_from_slice(&layer.pixel(x / 4, y / 4));
        }
    }
    let save = |name: &str, data: &[u8]| {
        let file = fs::File::create(dir.join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, 1280, 720);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(data)
            .unwrap();
    };
    save("brush-edges.png", &pixels);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = 255 - (((255 - u16::from(*channel)) * alpha + 127) / 255) as u8;
        }
        pixel[3] = 255;
    }
    save("brush-edges-white.png", &pixels);
}

#[test]
fn backspace_between_repeated_letters_preserves_the_last_letters_style() {
    let mut h = ready();
    key(&mut h, Key::T);
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    h.event(Event::Text("日日日".into()));
    h.step();
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    h.step();
    ctrl(&mut h, Key::Enter);
    h.query_all_by_label("大きさ")
        .last()
        .unwrap()
        .scroll_to_me();
    let _ = h.run_ok();
    h.query_all_by_label("大きさ").last().unwrap().click();
    h.step();
    h.event(Event::Text("36".into()));
    h.step();
    key(&mut h, Key::Enter);
    scroll_click(&mut h, "文字を打ち替える");
    key(&mut h, Key::ArrowLeft);
    key(&mut h, Key::Backspace);
    ctrl(&mut h, Key::Enter);
    let d = doc(&h);
    let layer = &d.editor.project().layers()[d.selected_index()];
    let settings = theo_core::typography::Settings::read(&layer.values).unwrap();
    assert_eq!(settings.text(), "日日");
    assert!(
        settings
            .spans
            .iter()
            .any(|s| s.range == (1..2) && s.style.size == Some(36.))
    );
}

#[test]
fn vertical_title_keeps_the_selected_word_through_insertion_move_and_export() {
    use theo_core::typography::{Latin, Settings};

    fn selected(h: &H) {
        assert_eq!(doc(h).selected_letters(), Some([1., 3.]));
    }
    fn settings(h: &H) -> Settings {
        selected(h);
        let s = Settings::read(&doc(h).editor.project().layers()[0].values).unwrap();
        assert_eq!(s.text(), "の海辺");
        assert!(s.spans.iter().all(|s| s.range == (1..3)));
        s
    }
    fn press(h: &mut H, label: &str) {
        // 値の前に同名の見出しがある。
        h.query_all_by_label(label).last().unwrap().scroll_to_me();
        let _ = h.run_ok();
        h.query_all_by_label(label).last().unwrap().click();
        h.step();
        selected(h);
    }
    fn enter(h: &mut H, label: &str, value: &str) {
        press(h, label);
        h.event(Event::Text(value.into()));
        h.step();
        key(h, Key::Enter);
        selected(h);
    }
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/typography");
    fs::create_dir_all(&dir).unwrap();

    for (name, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(860., 600.))] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut project = Project::new("海辺の朝".into(), 480, 480).unwrap();
        project.workspace.brush.color = [28, 44, 62];
        project.white = true;
        let folder = path.join("海辺の朝");
        storage::Writer::new(folder.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder.clone());
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(drawing_screen, app);
        wait(&mut h, |s| {
            s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
        });
        key(&mut h, Key::T);
        let point = doc(&h).rect.center() - vec2(20., 82.);
        h.hover_at(point);
        h.step();
        h.drag_at(point);
        h.step();
        h.drop_at(point);
        wait(&mut h, |s| s.doc.as_ref().unwrap().editing_letters());
        click(&mut h, "縦書き");
        h.event(Event::Ime(ImeEvent::Preedit {
            text: "のうみべ".into(),
            active_range_chars: Some(1..4),
        }));
        wait(&mut h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .displayed()
                .layers()
                .iter()
                .any(|l| l.values.get("text") == Some(&Value::Text("のうみべ".into())))
        });
        let p = doc(&h).displayed();
        let cells = render::lettering::letter_boxes(&p.layers()[0].values, p.size());
        assert!(cells[1][1] > cells[0][1] && cells[1][0] == cells[0][0]);
        assert_ne!(doc(&h).editor.project().layers()[0].content, Content::Text);
        h.hover_at(pos2(12., 10.));
        h.step();
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("ime-{name}.png")))
            .unwrap();
        if name == "narrow" {
            let pair = h.get_by_label("縦中横");
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(pair.rect()));
            pair.click();
            h.run_steps(3);
            let s = Settings::read(&doc(&h).displayed().layers()[0].values).unwrap();
            assert_eq!(s.latin, Latin::Pair);
            assert_eq!(s.text(), "のうみべ");
            assert!(doc(&h).editing_letters());
            h.event(Event::Ime(ImeEvent::Commit("の海辺".into())));
            h.step();
            assert_eq!(
                doc(&h).displayed().layers()[0].values["text"],
                Value::Text("の海辺".into())
            );
            continue;
        }
        h.event(Event::Ime(ImeEvent::Commit("の海辺".into())));
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().displayed().layers()[0]
                .values
                .get("text")
                == Some(&Value::Text("の海辺".into()))
        });
        for _ in 0..2 {
            h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowUp);
            h.step();
        }
        ctrl(&mut h, Key::Enter);
        selected(&h);
        press(&mut h, "横書き");
        assert_eq!(
            doc(&h).editor.project().layers()[0].values["vertical"],
            Value::Bool(false)
        );
        press(&mut h, "縦書き");
        assert_eq!(
            doc(&h).editor.project().layers()[0].values["vertical"],
            Value::Bool(true)
        );
        for (label, direction) in [
            ("寝かせる", Latin::Sideways),
            ("縦中横", Latin::Pair),
            ("立てる", Latin::Upright),
        ] {
            press(&mut h, label);
            assert_eq!(settings(&h).latin, direction);
        }
        let font = render::lettering::fonts()
            .find(|name| *name != render::lettering::fallback() && !name.ends_with(".ttc"))
            .expect("別の書体");
        press(&mut h, "文字の書体");
        h.step();
        press(&mut h, render::lettering::font_title(font));
        assert!(
            settings(&h)
                .spans
                .iter()
                .any(|s| s.style.font.as_deref() == Some(font))
        );
        press(&mut h, "太字");
        assert!(
            settings(&h)
                .spans
                .iter()
                .any(|s| s.style.bold == Some(true))
        );
        enter(&mut h, "字間", "6");
        assert!(
            settings(&h)
                .spans
                .iter()
                .any(|s| s.style.tracking == Some(6.))
        );
        press(&mut h, "ふりがなの入力");
        h.event(Event::Ime(ImeEvent::Preedit {
            text: "うみべ".into(),
            active_range_chars: Some(0..3),
        }));
        h.step();
        h.event(Event::Ime(ImeEvent::Commit("うみべ".into())));
        h.step();
        assert!(
            settings(&h)
                .spans
                .iter()
                .any(|s| s.style.ruby.as_deref() == Some("うみべ"))
        );
        press(&mut h, "全体と同じに戻す");
        assert!(settings(&h).spans.is_empty());
        enter(&mut h, "大きさ", "72");
        assert!(settings(&h).spans.iter().any(|s| s.style.size == Some(72.)));
        press(&mut h, "塗りの色");
        h.step();
        enter(&mut h, "R", "217");
        assert!(
            settings(&h)
                .spans
                .iter()
                .any(|s| s.style.color == Some([217, 44, 62, 255]))
        );
        if h.query_by_label("R").is_some() {
            h.get_by_label("塗りの色").click();
            h.step();
        }
        selected(&h);
        scroll_click(&mut h, "文字を打ち替える");
        key(&mut h, Key::Home);
        h.event(Event::Text("夏".into()));
        h.step();
        ctrl(&mut h, Key::Enter);
        let l = &doc(&h).editor.project().layers()[0];
        let settings = Settings::read(&l.values).unwrap();
        assert_eq!(settings.text(), "夏の海辺");
        assert!(
            settings
                .spans
                .iter()
                .any(|s| s.range == (2..4) && s.style.size == Some(72.))
        );
        let before = render::lettering::origin(&l.values, (480, 480));
        key(&mut h, Key::V);
        drag(&mut h, Vec2::ZERO, vec2(18., 0.));
        let d = doc(&h);
        let layer = &d.editor.project().layers()[0];
        let after = render::lettering::origin(&layer.values, (480, 480));
        assert!(after[0] > before[0]);
        let cells = render::lettering::letter_boxes(&layer.values, (480, 480));
        let root = d.path.clone();
        click(&mut h, "書き出す");
        click(&mut h, "書き出す");
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().export.label() == "書き出し完了"
        });
        let png = image::open(
            root.join("書き出し/作品-001")
                .join(format!("{}.png", doc(&h).editor.project().name)),
        )
        .unwrap()
        .into_rgba8();
        for (i, [x, y, w, h]) in cells.into_iter().enumerate() {
            let red = png.enumerate_pixels().any(|(a, b, c)| {
                (x..x + w).contains(&(a as f32))
                    && (y..y + h).contains(&(b as f32))
                    && c[0] > 150
                    && c[1] < 80
                    && c[3] > 100
            });
            assert_eq!(red, i >= 2);
        }
        let ws = &doc(&h).editor.project().workspace;
        let scale = ws.zoom / h.ctx.pixels_per_point();
        let image = Rect::from_center_size(
            doc(&h).rect.center() + Vec2::from(ws.pan),
            Vec2::splat(480. * scale),
        );
        let layer = &doc(&h).editor.project().layers()[0];
        let bounds = render::lettering::letter_boxes(&layer.values, (480, 480))
            .into_iter()
            .map(|[x, y, w, h]| {
                Rect::from_min_size(image.min + vec2(x, y) * scale, vec2(w, h) * scale)
            })
            .fold(Rect::NOTHING, Rect::union);
        let edge = bounds.center_bottom();
        p0::drag(&mut h, edge, edge - vec2(0., 100. * scale));
        let layer = &doc(&h).editor.project().layers()[0];
        assert!(Settings::read(&layer.values).unwrap().wrap > 0);
        let wrapped = render::lettering::letter_boxes(&layer.values, (480, 480));
        assert!(wrapped[3][0] < wrapped[0][0]);
    }
}

#[test]
fn drawing_photo_and_title() {
    let dir = env::var_os("THEO_DRAW_IMAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/screens/drawing")
        });
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(900., 650.))] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut project = Project::new("海辺の朝".into(), 480, 320).unwrap();
        project.workspace.brush.color = [255, 241, 209];
        let folder = path.join("海辺の朝");
        storage::Writer::new(folder.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder.clone());
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(drawing_screen, app);
        wait(&mut h, |s| {
            s.doc.as_ref().is_some_and(|d| d.rect.is_positive())
        });
        let mut rgba = vec![];
        for y in 0..320_i32 {
            for x in 0..480_i32 {
                let color = if (x - 360).pow(2) + (y - 130).pow(2) < 35 * 35 {
                    [255, 199, 119, 255]
                } else if y > 200 {
                    let depth = y - 201;
                    let band = depth / 4;
                    let offset = (band * 17 % 23) - 11;
                    let glint = (x - 360 - offset).abs() < 11 + (band * 13 % 29);
                    if glint && depth % 4 == 0 {
                        [255, 198 - depth as u8 / 3, 112, 255]
                    } else if (x + band * 37) % 83 < 21 && depth % 4 == 2 {
                        [69, 137, 144, 255]
                    } else {
                        [23, 102 - depth as u8 / 2, 125 - depth as u8 / 3, 255]
                    }
                } else if y > 178 + x / 5 || y > 166 + (480 - x) / 3 {
                    [42, 61, 83, 255]
                } else {
                    [
                        33 + (y / 2) as u8,
                        60 + (y / 3) as u8,
                        86 + (y / 4) as u8,
                        255,
                    ]
                };
                rgba.extend(color);
            }
        }
        let center = doc(&h).rect.center();
        h.hover_at(center);
        h.step();
        h.event(Event::PasteImage(Arc::new(
            ColorImage::from_rgba_unmultiplied([480, 320], &rgba),
        )));
        wait(&mut h, |s| {
            s.doc.as_ref().unwrap().editor.project().layers()[0].content == Content::Image
        });
        idle(&mut h);
        h.render()
            .unwrap()
            .save(dir.join(format!("photo-{name}.png")))
            .unwrap();
        assert_eq!(doc(&h).editor.project().layers().len(), 1);
        let photo = doc(&h).editor.project().layers()[0].clone();
        assert_eq!(photo.content, Content::Image);
        let asset = photo.values["image"].id().unwrap();
        key(&mut h, Key::I);
        drag(&mut h, Vec2::ZERO, Vec2::ZERO);
        assert_eq!(
            doc(&h).editor.project().workspace.brush.color,
            [113, 113, 126]
        );
        h.state_mut()
            .doc
            .as_mut()
            .unwrap()
            .editor
            .workspace()
            .brush
            .color = [255, 241, 209];
        key(&mut h, Key::T);
        let point = center - vec2(55., 42.);
        h.hover_at(point);
        h.step();
        h.drag_at(point);
        h.step();
        h.drop_at(point);
        h.run_steps(3);
        assert!(h.ctx.memory(|m| m.focused().is_some()));
        assert!(h.query_all_by_label("筆を選ぶ").next().is_none());
        assert!(h.query_all_by_label("明るさ").next().is_none());
        h.event(Event::Ime(ImeEvent::Preedit {
            text: "うみべ".into(),
            active_range_chars: Some(0..3),
        }));
        h.run_steps(2);
        h.render()
            .unwrap()
            .save(dir.join(format!("typing-{name}.png")))
            .unwrap();
        h.event(Event::Ime(ImeEvent::Commit("海辺".into())));
        // 変換確定のEnterを無視する期間を過ぎてから、別の操作で入力を終える。
        h.run_steps(12);
        ctrl(&mut h, Key::Enter);
        assert_eq!(doc(&h).editor.project().layers().len(), 2);
        let title = doc(&h).editor.project().layers()[1].clone();
        assert_eq!(title.values["text"], Value::Text("海辺".into()));
        scroll_click(&mut h, "文字を打ち替える");
        // egui の全選択は Windows の Ctrl+A でも command フラグを見る。
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run_steps(4);
        h.event(Event::Text("潮風".into()));
        h.run_steps(2);
        ctrl(&mut h, Key::Enter);
        assert_eq!(
            doc(&h).editor.project().layers()[1].values["text"],
            Value::Text("潮風".into())
        );
        click(&mut h, "全体を表示");
        scroll_click(&mut h, "太字");
        scroll_click(&mut h, "縦書き");
        h.hover_at(pos2(12., 10.));
        h.run_steps(3);
        h.render()
            .unwrap()
            .save(dir.join(format!("vertical-{name}.png")))
            .unwrap();
        assert_eq!(
            doc(&h).editor.project().layers()[1].values["vertical"],
            Value::Bool(true)
        );
        ctrl(&mut h, Key::Z);
        assert_ne!(
            doc(&h).editor.project().layers()[1].values.get("vertical"),
            Some(&Value::Bool(true))
        );
        idle(&mut h);
        h.render()
            .unwrap()
            .save(dir.join(format!("title-{name}.png")))
            .unwrap();
        scroll_click(&mut h, "右");
        let point =
            render::lettering::origin(&doc(&h).editor.project().layers()[1].values, (480, 320));
        click(&mut h, "作品を縦長にする");
        let p = doc(&h).editor.project();
        assert_eq!(p.size(), (320, 480));
        assert_eq!(
            render::lettering::origin(&p.layers()[1].values, p.size()),
            [point[0] - 160., point[1]]
        );
        h.render()
            .unwrap()
            .save(dir.join(format!("portrait-{name}.png")))
            .unwrap();
        ctrl(&mut h, Key::Z);
        assert_eq!(doc(&h).editor.project().size(), (480, 320));
        save_for_reopen(&mut h);
        drop(h);
        let mut h = harness(&path);
        h.state_mut().open(folder);
        wait(&mut h, |s| s.doc.is_some());
        let p = doc(&h).editor.project();
        let after = &p.layers()[1];
        assert_eq!(after.id, title.id);
        assert_eq!(after.values["text"], Value::Text("潮風".into()));
        assert_eq!(after.values["bold"], Value::Bool(true));
        for key in ["position.x", "position.y", "font"] {
            assert_eq!(after.values[key], title.values[key]);
        }
        assert_eq!(
            render::lettering::dimensions(p.asset_file(asset).unwrap()),
            Some((480, 320))
        );
    }
}

#[test]
fn drawing_region_reference_compare_and_export() {
    let mut h = ready();
    key(&mut h, Key::Q);
    drag(&mut h, vec2(-55., -30.), vec2(55., 30.));
    click(&mut h, "選択内に描く");
    stroke(&mut h);
    let original = doc(&h).editor.project().layers()[0].clone();
    assert_ne!(original.pixel(160, 100)[3], 0);
    let selected = doc(&h).selection();
    key(&mut h, Key::Q);
    click(&mut h, "移す");
    drag(&mut h, Vec2::ZERO, vec2(0., 38.));
    assert!(doc(&h).previewing());
    key(&mut h, Key::Num2);
    assert_eq!(doc(&h).screen_id(), "references");
    assert!(!doc(&h).warping());
    assert!(!doc(&h).previewing());
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "canvas");
    assert_eq!(doc(&h).selection(), selected);
    // 移した所は、画面を移っても残り、一度で戻せる。
    assert_ne!(doc(&h).editor.project().layers()[0], original);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0], original);
    click(&mut h, "移す");
    drag(&mut h, Vec2::ZERO, vec2(0., 38.));
    assert!(doc(&h).warping());
    click(&mut h, "案を比べる");
    assert_eq!(doc(&h).screen_id(), "compare");
    assert!(!doc(&h).warping());
    assert!(!doc(&h).previewing());
    click(&mut h, "作品に戻る");
    assert_eq!(doc(&h).selection(), selected);
    assert_ne!(doc(&h).editor.project().layers()[0], original);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0], original);
    click(&mut h, "移す");
    drag(&mut h, Vec2::ZERO, vec2(0., 38.));
    key(&mut h, Key::Enter);
    assert_ne!(doc(&h).editor.project().layers()[0], original);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layers()[0], original);

    let clean = doc(&h).editor.project();
    let expected = render::Renderer::new()
        .unwrap()
        .frame_at(clean, clean.selected_stage(), clean.workspace.time.into())
        .unwrap();
    key(&mut h, Key::Num2);
    references::pasted(&mut h);
    key(&mut h, Key::Escape);
    click(&mut h, "案を比べる");
    click(&mut h, "別の案を作る");
    click(&mut h, "表示");
    h.get_by_label("レイヤー1　非表示にする");
    assert_eq!(doc(&h).editor.project().layers()[0], original);
    h.get_by_label("案 1").click_secondary();
    h.run_steps(3);
    click(&mut h, "捨てる");
    click(&mut h, "作品に戻る");
    assert_eq!(doc(&h).selection(), selected);
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let dir = doc(&h).path.clone();
    let saved = storage::open(&dir).unwrap();
    assert_eq!(saved.layers()[0], original);
    assert_eq!(saved.items(theo_core::Kind::Reference).count(), 1);
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let png = image::open(
        dir.join("書き出し/作品-001")
            .join(format!("{}.png", doc(&h).editor.project().name)),
    )
    .unwrap()
    .into_rgba8();
    assert_eq!(png.dimensions(), (320, 200));
    assert!(png.into_raw() == expected);
}

#[test]
fn drawing_region_workflow() {
    let mut h = ready();
    key(&mut h, Key::Q);
    drag(&mut h, vec2(-65., -30.), vec2(-10., 30.));
    click(&mut h, "選択に追加");
    drag(&mut h, vec2(10., -30.), vec2(65., 30.));
    click(&mut h, "選択から除く");
    drag(&mut h, vec2(28., -30.), vec2(40., 30.));
    click(&mut h, "選択内に描く");
    drag(&mut h, vec2(-75., 0.), vec2(75., 0.));
    let original = doc(&h).editor.project().layers()[0].clone();
    assert!(!original.tiles().is_empty());
    assert_eq!(original.pixel(160, 100), [0; 4]);
    key(&mut h, Key::Q);
    click(&mut h, "移す");
    drag(&mut h, Vec2::ZERO, vec2(0., 38.));
    assert!(doc(&h).previewing());
    assert_eq!(doc(&h).editor.project().layers()[0], original);
    key(&mut h, Key::Escape);
    assert!(!doc(&h).previewing());
    click(&mut h, "移す");
    drag(&mut h, Vec2::ZERO, vec2(0., 38.));
    key(&mut h, Key::Enter);
    assert_ne!(doc(&h).editor.project().layers()[0], original);
    let p = doc(&h).editor.project();
    let (w, height) = p.size();
    let (x, y) = (0..height)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .find(|&(x, y)| p.layers()[0].pixel(x, y)[3] != 0 && original.pixel(x, y)[3] == 0)
        .expect("移動した線がある");
    let painted = p.layers()[0].pixel(x, y);
    click(&mut h, "選択範囲をマスクで隠す");
    let m = doc(&h).editor.project().layers()[0].mask.unwrap();
    let p = doc(&h).editor.project();
    assert_eq!(p.layer(m).unwrap().pixel(x, y)[3], 0);
    assert_eq!(p.layers()[0].pixel(x, y), painted);
    assert_eq!(p.sample(x, y), Some([255; 3]));
    click(&mut h, "マスクを無効にする");
    assert_ne!(doc(&h).editor.project().sample(x, y), Some([255; 3]));
    assert_eq!(
        doc(&h).editor.project().layers()[0].values.get("mask_off"),
        Some(&theo_core::Value::Bool(true))
    );
    click(&mut h, "マスクを使う");
    click(&mut h, "隠した所を戻す");
    let p = doc(&h).editor.project();
    assert_eq!(p.layer(m).unwrap().pixel(160, 100)[3], 255);
    assert_eq!(p.layer(m).unwrap().pixel(x, y)[3], 255);
    assert_eq!(p.layers()[0].pixel(x, y), painted);
    let dir = root().join("灯り");
    storage::Writer::new(dir.clone())
        .submit(p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    assert_eq!(storage::open(&dir).unwrap().layers(), p.layers());
}

// 75・76　囲みの縁と、同じ絵を続けて曲げた時の細部を同じ倍率で比べる。
#[test]
fn drawing_feather_and_bend_images() {
    let dir = drawing_output();
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("normal", vec2(1280., 800.)), ("narrow", vec2(900., 650.))] {
        let path = root();
        let state = p0::screen_state();
        let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
        let mut app = Studio::new(path.join("config"), path.clone(), Some(state));
        let mut project = Project::new("水面の反射".into(), 320, 200).unwrap();
        project.white = true;
        project.workspace.brush.color = [25, 83, 113];
        project.workspace.brush.diameter = 6.;
        let folder = path.join("水面の反射");
        storage::Writer::new(folder.clone())
            .submit(&project, Mode::Create)
            .recv()
            .unwrap()
            .unwrap();
        app.open(folder);
        let mut h = Harness::builder()
            .renderer(gpu)
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .with_size(size)
            .build_ui_state(drawing_screen, app);
        h.run_steps(6);
        key(&mut h, Key::Q);
        drag(&mut h, vec2(-90., -50.), vec2(90., 50.));
        scroll_click(&mut h, "ぼかす");
        scroll_click(&mut h, "選択内に描く");
        assert!(doc(&h).editor.selection.is_some());
        assert_eq!(doc(&h).state.drawing.mode, "");
        for y in [-25., 0., 25.] {
            drag(&mut h, vec2(-120., y), vec2(120., y));
        }
        let original = doc(&h).editor.project().layers()[0].clone();
        assert!((0..320).any(|x| matches!(original.pixel(x, 100)[3], 1..=254)));
        key(&mut h, Key::Q);
        idle(&mut h);
        click(&mut h, "全体を表示");
        let zoom = doc(&h).editor.project().workspace.zoom;
        assert!(zoom > 1.);
        h.hover_at(pos2(12., 10.));
        h.run_steps(3);
        let before = h.render().unwrap();
        before
            .save(dir.join(format!("bend-before-{name}.png")))
            .unwrap();
        for dy in [12., 15.] {
            scroll_click(&mut h, "曲げる");
            drag(&mut h, Vec2::ZERO, vec2(0., dy * zoom));
            if dy == 12. {
                h.render()
                    .unwrap()
                    .save(dir.join(format!("bending-{name}.png")))
                    .unwrap();
            }
            assert!(doc(&h).previewing());
            key(&mut h, Key::Enter);
            assert!(!doc(&h).previewing());
        }
        let bent = &doc(&h).editor.project().layers()[0];
        assert_ne!(bent.tiles(), original.tiles());
        assert_eq!(bent.pixel(0, 100), original.pixel(0, 100));
        idle(&mut h);
        assert_eq!(doc(&h).editor.project().workspace.zoom, zoom);
        h.hover_at(pos2(12., 10.));
        h.run_steps(3);
        let after = h.render().unwrap();
        after
            .save(dir.join(format!("bend-after-{name}.png")))
            .unwrap();
        assert_eq!(before.dimensions(), after.dimensions());
        let (w, height) = before.dimensions();
        let row = w as usize * 4;
        let mut pair = Vec::with_capacity(row * height as usize * 2);
        for (left, right) in before
            .as_raw()
            .chunks_exact(row)
            .zip(after.as_raw().chunks_exact(row))
        {
            pair.extend_from_slice(left);
            pair.extend_from_slice(right);
        }
        let file = fs::File::create(dir.join(format!("bend-pair-{name}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, w * 2, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&pair)
            .unwrap();
        scroll_click(&mut h, "選択内を隠す");
        assert!(doc(&h).editor.project().layers()[0].mask.is_some());
        scroll_click(&mut h, "マスクを無効にする");
        h.hover_at(pos2(12., 10.));
        h.run_steps(4);
        h.render()
            .unwrap()
            .save(dir.join(format!("mask-off-{name}.png")))
            .unwrap();
        scroll_click(&mut h, "マスクを使う");
        h.hover_at(pos2(12., 10.));
        h.run_steps(4);
        h.render()
            .unwrap()
            .save(dir.join(format!("mask-{name}.png")))
            .unwrap();
        scroll_click(&mut h, "マスクを無効にする");
        click(&mut h, "選択したレイヤーを編集");
        click(&mut h, "複製");
        scroll_click(&mut h, "重ね方・グループ　通常");
        h.run_steps(8);
        assert!(h.query_by_label("乗算").is_some());
        h.render()
            .unwrap()
            .save(dir.join(format!("blend-{name}.png")))
            .unwrap();
    }
}

#[test]
fn drawing_clip_blend_group_reopen() {
    let mut h = ready();
    stroke(&mut h);
    click(&mut h, "選択したレイヤーを編集");
    click(&mut h, "複製");
    assert_eq!(doc(&h).editor.project().layers().len(), 2);
    click(&mut h, "下のレイヤーで切り抜く");
    assert!(doc(&h).editor.project().layers()[1].clip);
    scroll_click(&mut h, "重ね方・グループ　通常");
    click(&mut h, "乗算");
    assert_eq!(
        doc(&h).editor.project().layers()[1].blend,
        theo_core::Blend::Multiply
    );
    scroll_click(&mut h, "重ね方・グループ　乗算");
    click(&mut h, "下のレイヤーとまとめる");
    let p = doc(&h).editor.project();
    let folder = p
        .layers()
        .iter()
        .find(|l| l.content == Content::Folder)
        .unwrap()
        .uid();
    assert_eq!(
        p.layers()
            .iter()
            .filter(|l| l.parent == Some(folder))
            .count(),
        2
    );
    save_for_reopen(&mut h);
    let d = doc(&h);
    assert_eq!(
        storage::open(&d.path).unwrap().layers(),
        d.editor.project().layers()
    );
}

#[test]
fn leaving_a_moved_region_keeps_the_visible_pixels_until_undo() {
    let mut h = ready();
    drag(&mut h, vec2(-12., 0.), vec2(12., 0.));
    let before = doc(&h).editor.project().layers()[0].clone();
    key(&mut h, Key::Q);
    drag(&mut h, vec2(-30., -20.), vec2(30., 20.));
    click(&mut h, "移す");
    drag(&mut h, Vec2::ZERO, vec2(0., 38.));
    let d = h.state_mut().doc.as_mut().unwrap();
    let moved = d.displayed().layers()[0].clone();
    assert_ne!(before, moved);
    d.visit("compare");
    assert_eq!(d.editor.project().layers()[0], moved);
    d.history(true);
    assert_eq!(d.editor.project().layers()[0], before);
}

#[test]
fn moving_cloth_draw_erase_undo_reopen_and_export() {
    use theo_core::{Kind, Op};
    mod model {
        include!("../../../../render/src/scene/surface/lines/cloth.rs");
        pub fn bytes() -> Vec<u8> {
            cloth()
        }
    }
    let path = root();
    let dir = path.join("布");
    let shots = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/surface-lines");
    fs::create_dir_all(&shots).unwrap();
    let p = Project::new("布".into(), 320, 200).unwrap();
    storage::Writer::new(dir.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.is_some());
    let file = path.join("布.glb");
    fs::write(&file, model::bytes()).unwrap();
    let d = h.state_mut().doc.as_mut().unwrap();
    assert!(REG.route(
        d,
        &incoming::Target::Screen("scene"),
        incoming::Input::File(file),
        Pos2::ZERO
    ));
    wait(&mut h, |s| {
        s.doc.as_ref().is_some_and(|d| {
            d.editor
                .project()
                .items(Kind::Object)
                .any(|i| i.link("model").is_some())
        })
    });
    let d = h.state_mut().doc.as_mut().unwrap();
    let p = d.editor.project();
    let obj = p
        .items(Kind::Object)
        .find(|i| i.link("model").is_some())
        .unwrap();
    assert_eq!(obj.values.get("useMorph"), Some(&Value::Bool(true)));
    let id = obj.id;
    let camera = p.item(p.selected_stage()).unwrap().link("camera").unwrap();
    d.apply_ops(
        [
            ("position.x", 0.),
            ("position.y", 0.),
            ("position.z", 3.),
            ("rotation.x", 0.),
            ("rotation.y", 0.),
        ]
        .map(|(key, x)| Op::Set(camera.at(key), Value::Number(x)))
        .to_vec(),
    );
    d.editor.workspace().brush.color = [220, 42, 24];
    d.editor.workspace().brush.diameter = 4.;
    d.select([id]);
    key(&mut h, Key::B);
    click(&mut h, "物に描く");
    let ink = |p: &Project| {
        let items: Vec<_> = p
            .items(Kind::Paint)
            .filter(|i| i.link("object") == Some(id))
            .collect();
        assert_eq!(items.len(), 1);
        items[0].values["faceLines"].clone()
    };
    drag(&mut h, vec2(-16., 0.), Vec2::ZERO);
    let first = ink(doc(&h).editor.project());
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.workspace().time = 0.5;
    d.refresh = true;
    h.step();
    let outline = |p: &Project| {
        let mut cache = theo_core::Cache::default();
        let frame = theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache)
            .unwrap();
        let pose = render::scene::surface::lines::Pose::new(p, frame, id).unwrap();
        let item = p
            .items(Kind::Paint)
            .find(|i| i.link("object") == Some(id))
            .unwrap();
        pose.outline(item, 0).unwrap()
    };
    let original = outline(doc(&h).editor.project());
    let zoom = doc(&h).editor.project().workspace.zoom;
    let start = (Vec2::from(original[0]) - vec2(160., 100.)) * zoom;
    key(&mut h, Key::V);
    drag(&mut h, start, start);
    drag(&mut h, start, start + vec2(0., 6. * zoom));
    let edited = outline(doc(&h).editor.project());
    assert!((edited[0][1] - original[0][1] - 6.).abs() < 0.2);
    assert_eq!(edited.last(), original.last());
    assert_eq!(doc(&h).editor.project().workspace.time, 0.5);
    key(&mut h, Key::B);
    drag(&mut h, vec2(0., 12.), vec2(16., 12.));
    let both = ink(doc(&h).editor.project());
    assert_ne!(first, both);
    key(&mut h, Key::E);
    click(&mut h, "なぞった所");
    let diameter = doc(&h).editor.project().workspace.brush.diameter;
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .editor
        .workspace()
        .brush
        .diameter = 2.;
    let end = start + vec2(0., 6. * zoom);
    drag(&mut h, end, end + vec2(0., zoom));
    let cut = outline(doc(&h).editor.project());
    assert!(cut.len() < edited.len());
    assert_eq!(cut.last(), edited.last());
    ctrl(&mut h, Key::Z);
    assert_eq!(ink(doc(&h).editor.project()), both);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .editor
        .workspace()
        .brush
        .diameter = diameter;
    drag(&mut h, vec2(0., 12.), vec2(16., 12.));
    assert_ne!(ink(doc(&h).editor.project()), both);
    ctrl(&mut h, Key::Z);
    assert_eq!(ink(doc(&h).editor.project()), both);
    key(&mut h, Key::B);
    idle(&mut h);
    for (name, size) in [("wide", vec2(1280., 800.)), ("narrow", vec2(860., 600.))] {
        h.set_size(size);
        h.step();
        let toggle = h.get_by_label("物に描く").rect();
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(toggle));
        let center = doc(&h).rect.center();
        h.hover_at(center);
        h.step();
        drain(&h);
        h.render()
            .unwrap()
            .save(shots.join(format!("{name}.png")))
            .unwrap();
    }
    click(&mut h, "絵に描く");
    click(&mut h, "物に描く");
    h.state_mut().doc.as_mut().unwrap().write(Mode::Save);
    idle(&mut h);
    drop(h);
    let saved = storage::open(&dir).unwrap();
    assert_eq!(ink(&saved), both);
    assert_eq!(outline(&saved), edited);
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(dir.clone());
    wait(&mut h, |s| s.doc.is_some());
    let picture = doc(&h).editor.project().clone();
    click(&mut h, "書き出す");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let out = dir.join("書き出し/作品-001");
    let png = fs::read_dir(out)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "png"))
        .unwrap();
    let pixels = image::open(png).unwrap().into_rgba8().into_raw();
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|&[r, g, b, _]| r > 180 && g < 80 && b < 80)
    );
    assert!(
        pixels
            == render::Renderer::new()
                .unwrap()
                .frame_at(
                    &picture,
                    picture.selected_stage(),
                    picture.workspace.time.into()
                )
                .unwrap()
    );
}

#[test]
fn interrupted_brush_keeps_one_undoable_line_without_a_tail() {
    let mut h = ready();
    for action in ["undo", "tool", "outside", "save"] {
        let c = doc(&h).rect.center();
        let d = h.state_mut().doc.as_mut().unwrap();
        d.tool(Key::B);
        h.hover_at(c);
        h.step();
        h.drag_at(c);
        h.step();
        h.hover_at(c + vec2(28., 0.));
        h.step();
        let d = h.state_mut().doc.as_mut().unwrap();
        assert!(d.painting);
        match action {
            "undo" => d.history(true),
            "tool" => d.tool(Key::E),
            "save" => d.write(Mode::Save),
            _ => {
                h.event(Event::PointerGone);
                h.step();
            }
        }
        h.drop_at(if action == "outside" {
            pos2(-5., c.y)
        } else {
            c + vec2(28., 0.)
        });
        h.step();
        h.hover_at(c + vec2(0., 50.));
        h.step();
        let d = h.state_mut().doc.as_mut().unwrap();
        assert!(!d.painting);
        assert_ne!(d.editor.project().layers()[0].pixel(160, 100)[3], 0);
        assert_eq!(d.editor.project().layers()[0].pixel(160, 140)[3], 0);
        d.history(true);
        assert_eq!(d.editor.project().layers()[0].pixel(160, 100)[3], 0);
        d.write(Mode::Save);
        idle(&mut h);
        assert_eq!(
            storage::resume(&doc(&h).path).unwrap().project.layers()[0].pixel(160, 100)[3],
            0
        );
    }
}

fn composing_title() -> H {
    let mut h = ready();
    key(&mut h, Key::T);
    let point = doc(&h).rect.center();
    h.hover_at(point);
    h.step();
    h.drag_at(point);
    h.step();
    h.drop_at(point);
    wait(&mut h, |s| s.doc.as_ref().unwrap().editing_letters());
    h.event(Event::Ime(ImeEvent::Preedit {
        text: "あめ".into(),
        active_range_chars: Some(0..2),
    }));
    wait(&mut h, |s| has_rain(s.doc.as_ref().unwrap().displayed()));
    h
}

fn has_rain(p: &Project) -> bool {
    p.layers()
        .iter()
        .filter(|l| l.values.get("text") == Some(&Value::Text("あめ".into())))
        .count()
        == 1
}

#[test]
fn opening_another_work_during_conversion_keeps_the_title_only_in_the_first() {
    let mut h = composing_title();
    let first = doc(&h).path.clone();
    let second = first.with_file_name("晴れ");
    storage::Writer::new(second.clone())
        .submit(
            &Project::new("晴れ".into(), 320, 200).unwrap(),
            Mode::Create,
        )
        .recv()
        .unwrap()
        .unwrap();
    h.state_mut().open(second.clone());
    wait(&mut h, |s| s.doc.as_ref().unwrap().path == second);
    h.event(Event::Ime(ImeEvent::Commit("雨".into())));
    h.step();
    assert!(
        doc(&h)
            .displayed()
            .layers()
            .iter()
            .all(|l| l.content != Content::Text)
    );
    h.state_mut().open(first.clone());
    wait(&mut h, |s| s.doc.as_ref().unwrap().path == first);
    assert!(has_rain(doc(&h).editor.project()));
}

#[test]
fn switching_target_during_conversion_saves_one_title_without_overwriting_another_layer() {
    use theo_core::{FIRST, Grant, Item, Kind, Layer, Op, Origin};
    for action in ["layer", "tool", "save", "adopt"] {
        let mut h = composing_title();
        let d = h.state_mut().doc.as_mut().unwrap();
        let mut other = Layer::screen(2, FIRST, "空".into(), Content::Text);
        other.values.insert("text".into(), Value::Text("空".into()));
        let uid = other.uid();
        d.apply_ops(vec![Op::Layer(Box::new(other), 1)]);
        match action {
            "layer" => d.select([uid]),
            "tool" => d.tool(Key::B),
            "adopt" => {
                let p = d.editor.project();
                let id = p.next_id(Kind::Variant);
                let batch = p.batch(
                    Origin::Screen,
                    vec![Op::Set(uid.at("opacity"), Value::Number(80.))],
                );
                d.editor
                    .propose(Item::new(id, Some(FIRST)), batch, &Grant::manual())
                    .unwrap();
                d.visit("compare");
                d.adopt(&[(id, [1].into())].into()).unwrap();
                d.changed();
            }
            _ => {}
        }
        h.step();
        let d = h.state_mut().doc.as_mut().unwrap();
        d.write(Mode::Save);
        idle(&mut h);
        let p = storage::resume(&doc(&h).path).unwrap().project;
        assert!(has_rain(&p), "{action}");
        let other = p.layers().iter().find(|l| l.uid() == uid).unwrap();
        assert_eq!(other.values["text"], Value::Text("空".into()));
        if action == "adopt" {
            assert_eq!(other.opacity, 80);
        }
    }
}

#[test]
fn large_lists_allow_picking_a_brush_drawing_and_opening_ideas() {
    use theo_core::{FIRST, Grant, Item, Kind, Layer, Op, Origin};
    let mut h = ready();
    let d = h.state_mut().doc.as_mut().unwrap();
    let config = root();
    let brushes: std::collections::BTreeMap<_, _> = (1..=100)
        .map(|i| {
            let mut b = d.editor.project().workspace.brush.clone();
            b.diameter = i as f32;
            (format!("細筆{i:03}"), b)
        })
        .collect();
    fs::write(
        config.join("brushes.json"),
        serde_json::to_vec(&brushes).unwrap(),
    )
    .unwrap();
    d.load_brushes(&config);
    let ops = (2..=500)
        .map(|id| {
            let l = Layer::screen(id, FIRST, format!("層{id}"), Content::Folder);
            Op::Layer(Box::new(l), (id - 1) as usize)
        })
        .collect();
    d.editor.manual(ops).unwrap();
    d.editor.workspace().selected = 1;
    for _ in 0..100 {
        let p = d.editor.project();
        let id = p.next_id(Kind::Variant);
        d.editor
            .propose(
                Item::new(id, Some(FIRST)),
                p.batch(Origin::Screen, vec![]),
                &Grant::manual(),
            )
            .unwrap();
    }
    d.refresh = true;
    let start = Instant::now();
    h.step();
    h.get_by_label("筆を選ぶ").click();
    // 窓は、大きさを測る一コマの後に出る。
    h.run_steps(3);
    h.get_by_label("細筆100").scroll_to_me();
    let _ = h.run_ok();
    h.get_by_label("細筆100").click();
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .workspace
            .brush
            .diameter
            == 100.
    });
    stroke(&mut h);
    assert_ne!(doc(&h).editor.project().layers()[0].pixel(160, 100)[3], 0);
    h.state_mut().doc.as_mut().unwrap().visit("compare");
    h.step();
    h.get_by_label("AIに頼む");
    let p = doc(&h).editor.project();
    assert_eq!(p.items(Kind::Variant).count(), 100);
    assert_eq!(p.layers().len(), 500);
    eprintln!("一覧を開いて描き、案に移るまで {:?}", start.elapsed());
}

#[test]
fn drag_ink_onto_ball_and_undo_keeps_original_stroke() {
    let mut h = ready();
    key(&mut h, Key::B);
    drag(&mut h, vec2(-48., 0.), vec2(-24., 0.));
    let layer = doc(&h).editor.project().layers()[0].clone();
    key(&mut h, Key::W);
    click(&mut h, "追加");
    click(&mut h, "球");
    let ball = doc(&h).selection()[0];
    click(&mut h, "レイヤー1");
    key(&mut h, Key::V);
    drag(&mut h, vec2(-36., 0.), Vec2::ZERO);
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&layer.uid().at("follow"))
            .unwrap(),
        Value::Ref(Some(ball))
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).editor.project().layer(layer.uid()).unwrap(), &layer);
}

#[test]
fn draw_on_blank_attach_to_ball_release_undo_and_export() {
    let path = root();
    let folder = path.join("絵");
    let p = Project::new("絵".into(), 320, 200).unwrap();
    storage::Writer::new(folder.clone())
        .submit(&p, Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let state = p0::screen_state();
    let gpu = egui_kittest::wgpu::WgpuTestRenderer::from_render_state(state.clone());
    let mut h = Harness::builder()
        .renderer(gpu)
        .with_step_dt(1. / 30.)
        .with_size(vec2(1280., 800.))
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    h.state_mut().open(folder.clone());
    wait(&mut h, |s| s.doc.is_some());
    h.step();
    key(&mut h, Key::O);
    drag(&mut h, vec2(-48., -15.), vec2(-18., 15.));
    key(&mut h, Key::W);
    click(&mut h, "追加");
    click(&mut h, "球");
    h.get_by_label("レイヤー1").click_secondary();
    h.run_steps(3);
    click(&mut h, "物に付ける");
    let row_geometry = |h: &H, id: u64| {
        let (row, name) = h
            .ctx
            .data(|data| data.get_temp::<(Rect, Rect)>(Id::unique(("layer-name", id))))
            .unwrap();
        let hit = h.get_by_label("レイヤー1").rect();
        (
            row,
            name.left() - row.left(),
            hit.translate(-row.min.to_vec2()),
        )
    };
    let ordinary = row_geometry(&h, doc(&h).editor.project().workspace.selected);
    drag(&mut h, Vec2::ZERO, Vec2::ZERO);
    // 白紙に形を描くと、空の層は形の層に置き換わる。
    let uid = doc(&h).selection()[0];
    let attached = |h: &H| {
        doc(h)
            .editor
            .project()
            .read_value(&uid.at("follow"))
            .unwrap()
            .id()
    };
    let ball = attached(&h).expect("球に付く");
    let check_row = |h: &H| {
        let (row, left, hit) = row_geometry(h, uid.1);
        let indent = 12_f32.min((row.width() - 148.).max(0.));
        let base = if (row.width() < 145.) == (ordinary.0.width() < 145.) {
            ordinary.1
        } else if row.width() < 145. {
            88.
        } else {
            100.
        };
        assert_eq!(left, base + indent);
        assert_eq!(hit.left(), ordinary.2.left() + indent);
        assert_eq!(hit.height(), ordinary.2.height());
        assert_eq!(hit.right(), row.width());
        assert!(hit.is_positive());
    };
    check_row(&h);
    let d = h.state_mut().doc.as_mut().unwrap();
    let keys = [(ball.at("position.x"), 0.2), (ball.at("rotation.y"), 18.)]
        .into_iter()
        .flat_map(|(addr, end)| {
            [(0., 0.), (1., end)].map(|(t, value): (f64, f64)| {
                theo_core::Op::PutKey(theo_core::Key::new(
                    0,
                    addr.clone(),
                    t.into(),
                    Value::Number(value),
                ))
            })
        })
        .collect();
    d.editor.manual(keys).unwrap();
    d.editor.workspace().time = 0.5;
    d.changed();
    h.step();
    let point = |h: &H| {
        let d = doc(h);
        let p = d.editor.project();
        let l = p.layer(uid).unwrap();
        let Content::Vector(lines) = &l.content else {
            panic!()
        };
        let xy = render::scene::surface::follow::projection(p, l)
            .unwrap()
            .screen(lines[0].points[0].xy);
        d.follow_image.min
            + vec2(xy[0] as f32, xy[1] as f32) * (d.follow_image.width() / p.size().0 as f32)
    };
    let start = point(&h);
    let offset = start - doc(&h).rect.center();
    drag(&mut h, offset, offset);
    let handle = |h: &H| {
        h.ctx
            .data(|data| data.get_temp::<Pos2>(Id::unique(("line-point", uid.1, 0_usize))))
            .unwrap()
    };
    assert!(handle(&h).distance(start) < 0.1);
    for label in ["板", "視点を向く", "画面を向く"] {
        click(&mut h, label);
        if label != "画面を向く" {
            click(&mut h, "物の後ろに隠れる");
        }
        let d = doc(&h);
        let p = d.editor.project();
        let l = p.layer(uid).unwrap();
        let Content::Vector(lines) = &l.content else {
            panic!()
        };
        let map = render::scene::surface::follow::projection(p, l).unwrap();
        for (i, pt) in lines[0].points.iter().enumerate() {
            let xy = map.screen(pt.xy);
            assert!(map.visible(xy), "{label} {i}");
            let expected = d.follow_image.min
                + vec2(xy[0] as f32, xy[1] as f32) * (d.follow_image.width() / p.size().0 as f32);
            let actual = h
                .ctx
                .data(|data| data.get_temp::<Pos2>(Id::unique(("line-point", uid.1, i))))
                .unwrap();
            assert!(actual.distance(expected) < 0.1, "{label} {i}");
        }
    }
    let start = point(&h);
    let offset = start - doc(&h).rect.center();
    let end = start + vec2(12., 8.);
    h.drag_at(start);
    h.step();
    h.hover_at(end);
    h.step();
    key(&mut h, Key::Escape);
    h.drop_at(end);
    h.step();
    assert!(point(&h).distance(start) < 0.1);
    drag(&mut h, offset, offset + vec2(12., 8.));
    assert!(point(&h).distance(end) < 0.1);
    ctrl(&mut h, Key::Z);
    assert!(point(&h).distance(start) < 0.1);
    for label in [
        "画面を向く",
        "視点を向く",
        "板",
        "物の後ろに隠れる",
        "その他",
        "物に付ける",
        "外す",
        "消える",
        "端に止まる",
    ] {
        assert!(
            include_str!("../../../../../docs/Screen-Words.md").contains(label),
            "{label}"
        );
    }
    click(&mut h, "その他");
    click(&mut h, "端に止まる");
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&uid.at("followEdge"))
            .unwrap(),
        Value::Bool(true)
    );
    click(&mut h, "板");
    assert_eq!(
        doc(&h)
            .editor
            .project()
            .read_value(&uid.at("followHide"))
            .unwrap(),
        Value::Bool(true)
    );
    click(&mut h, "視点を向く");
    click(&mut h, "物の後ろに隠れる");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/follow");
    fs::create_dir_all(&dir).unwrap();
    for (name, size) in [("wide", vec2(1280., 800.)), ("narrow", vec2(860., 600.))] {
        h.set_size(size);
        h.step();
        h.ctx
            .data_mut(|data| data.remove::<Pos2>(Id::unique(("line-point", uid.1, 0_usize))));
        click(&mut h, "全体を表示");
        check_row(&h);
        assert!(handle(&h).distance(point(&h)) < 0.1);
        assert!(doc(&h).rect.contains(handle(&h)));
        for label in [
            "画面を向く",
            "視点を向く",
            "板",
            "物の後ろに隠れる",
            "その他",
        ] {
            let rect = h.get_by_label(label).rect();
            assert!(
                Rect::from_min_size(Pos2::ZERO, size).contains_rect(rect),
                "{label}"
            );
        }
        drain(&h);
        h.render()
            .unwrap()
            .save(dir.join(format!("{name}.png")))
            .unwrap();
    }
    click(&mut h, "画面を向く");
    h.set_size(vec2(1280., 800.));
    h.step();
    h.get_by_label("レイヤー1").click_secondary();
    h.run_steps(3);
    click(&mut h, "外す");
    assert_eq!(attached(&h), None);
    ctrl(&mut h, Key::Z);
    assert_eq!(attached(&h), Some(ball));
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let saved = storage::open(&folder).unwrap();
    assert_eq!(
        saved.read_value(&uid.at("follow")).unwrap().id(),
        Some(ball)
    );
    click(&mut h, "書き出す");
    click(&mut h, "一枚");
    click(&mut h, "書き出す");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().export.label() == "書き出し完了"
    });
    let png = image::open(exported_still(&folder)).unwrap().into_rgba8();
    let expected = render::Renderer::new()
        .unwrap()
        .frame(&saved, saved.workspace.time)
        .unwrap();
    assert!(png.into_raw() == expected);
}

#[test]
fn gradient_sky_reopens_and_exports_the_keyed_colors() {
    use theo_core::{Key as Point, Op};
    let mut h = ready();
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .editor
        .workspace()
        .brush
        .color = [18, 36, 116];
    click(&mut h, "グラデーション");
    drag(&mut h, vec2(0., -40.), vec2(0., 40.));
    let d = doc(&h);
    let project = d.editor.project();
    assert_eq!(project.layers().len(), 1, "{}", d.error);
    let layer = &project.layers()[d.selected_index()];
    let id = layer.uid();
    let end = layer.values["gradient_end"].clone();
    drag(&mut h, vec2(0., 40.), vec2(22., 30.));
    assert_ne!(
        doc(&h).editor.project().layer(id).unwrap().values["gradient_end"],
        end
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(
        doc(&h).editor.project().layer(id).unwrap().values["gradient_end"],
        end
    );
    click(&mut h, "色の帯");
    let d = h.state_mut().doc.as_mut().unwrap();
    let mid = id.at("gradient_pos2");
    assert!(
        d.editor
            .project()
            .read_value(&mid)
            .unwrap()
            .number()
            .unwrap()
            > 40.
    );
    let color = id.at("gradient_color1");
    let key = |t: f64, v| Op::PutKey(Point::new(0, color.clone(), t.into(), Value::Color(v)));
    d.apply_ops(vec![key(0., [1., 0.25, 0., 1.]), key(1., [0., 1., 0., 1.])]);
    let renderer = render::Renderer::new().unwrap();
    let expected = renderer.frame(d.editor.project(), 0.).unwrap();
    save_for_reopen(&mut h);
    let saved = storage::open(&doc(&h).path).unwrap();
    let export = |time| {
        image::load_from_memory(&render::png(&saved, time).unwrap())
            .unwrap()
            .into_rgba8()
    };
    let sky = export(0.);
    assert!(sky.as_raw() == &expected);
    let top = sky.get_pixel(160, 0);
    assert!(top[2] > 100 && top[0] < 30);
    let low = sky.get_pixel(160, 199);
    assert!(low[0] > 240 && low[2] < 10);
    let later = export(1.);
    assert!(later.get_pixel(160, 199)[1] > 240 && later.get_pixel(160, 199)[0] < 10);
}

#[test]
fn painted_materials_follow_the_ball_and_survive_png_export() {
    use theo_core::{Id as Obj, Kind, Op};
    let path = root();
    let folder = path.join("球の表面");
    let mut e = buoy();
    let ball = Obj(Kind::Object, 1);
    e.manual(vec![
        Op::Set(
            Obj(Kind::Sky, 1).at("ambient"),
            Value::Color([0.28, 0.32, 0.4, 1.]),
        ),
        Op::Set(Obj(Kind::Material, 1).at("metallic"), Value::Number(0.55)),
    ])
    .unwrap();
    let brush = &mut e.workspace().brush;
    brush.color = [255, 48, 16];
    brush.diameter = 14.;
    brush.opacity = 255;
    storage::Writer::new(folder.clone())
        .submit(e.project(), Mode::Create)
        .recv()
        .unwrap()
        .unwrap();
    let mut h = harness(&path);
    h.state_mut().open(folder.clone());
    wait(&mut h, |s| s.doc.is_some());
    let renderer = render::Renderer::new().unwrap();
    let picture = |h: &H| renderer.frame(doc(h).editor.project(), 0.).unwrap();
    let original = picture(&h);
    click(&mut h, "追加するレイヤーを選ぶ");
    click(&mut h, "立体に描く");
    let stroke = |h: &mut H, y: f32| {
        let zoom = doc(h).editor.project().workspace.zoom;
        drag(h, vec2(-12., y) * zoom, vec2(12., y) * zoom);
    };
    click(&mut h, "つや");
    stroke(&mut h, -20.);
    let glossy = picture(&h);
    assert!(glossy != original);
    ctrl(&mut h, Key::Z);
    assert!(picture(&h) == original);
    assert_eq!(doc(&h).editor.project().items(Kind::Paint).count(), 0);
    ctrl(&mut h, Key::Y);
    assert!(picture(&h) == glossy);
    click(&mut h, "つやを消す");
    stroke(&mut h, -20.);
    let matte = picture(&h);
    assert!(matte != glossy && matte != original);
    click(&mut h, "へこみ");
    stroke(&mut h, 20.);
    let dent = picture(&h);
    assert!(dent != matte);
    click(&mut h, "盛り上げる");
    stroke(&mut h, 20.);
    let raised = picture(&h);
    assert!(raised != dent && raised != matte);
    click(&mut h, "光");
    stroke(&mut h, 0.);
    let lit = picture(&h);
    let red = |image: &[u8], x: usize| image[(100 * 320 + x) * 4];
    assert!(red(&lit, 160).saturating_sub(red(&raised, 160)) > 40);
    let d = h.state_mut().doc.as_mut().unwrap();
    let light = d.editor.project().workspace.selected;
    d.apply_ops(vec![Op::Set(
        Obj(Kind::Layer, light).at("opacity"),
        Value::Number(64.),
    )]);
    let dim = picture(&h);
    assert!(red(&raised, 160) < red(&dim, 160) && red(&dim, 160) < red(&lit, 160));
    let d = h.state_mut().doc.as_mut().unwrap();
    d.apply_ops(vec![Op::Set(
        Obj(Kind::Layer, light).at("opacity"),
        Value::Number(255.),
    )]);
    d.editor.toggle_visibility(light).unwrap();
    assert!(picture(&h) == raised);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.editor.toggle_visibility(light).unwrap();
    d.apply_ops(vec![Op::Set(ball.at("position.x"), Value::Number(0.5))]);
    let moved = picture(&h);
    assert!(red(&moved, 160) < red(&lit, 160));
    assert!(red(&moved, 200) > red(&lit, 200));
    save_for_reopen(&mut h);
    drop(h);
    let reopened = storage::open(&folder).unwrap();
    let png = render::png(&reopened, 0.).unwrap();
    assert!(
        image::load_from_memory(&png)
            .unwrap()
            .into_rgba8()
            .into_raw()
            == moved
    );
}
