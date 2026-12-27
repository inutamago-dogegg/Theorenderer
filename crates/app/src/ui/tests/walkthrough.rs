use super::*;

#[test]
#[ignore = "画面と作品を記録する"]
fn walkthrough() {
    let path = root();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(if std::env::var("WALK").as_deref() == Ok("narrow") {
            vec2(820., 720.)
        } else {
            vec2(1280., 800.)
        })
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/images/core");
    let script = match std::env::var("WALK").as_deref() {
        Ok("night") => format!(
            "{}{}",
            include_str!("../../../../../tests/night.txt"),
            "click 案を比べる\nclick 別の案を作る\nopacity 58\nshot 07\nclick 案を捨てる\nclick 作品に戻る\nctrl S\nopen\nshot 08"
        ),
        Ok("birds") => format!(
            "{}{}",
            include_str!("../../../../../tests/birds.txt"),
            "click 案を比べる\nclick 別の案を作る\nopacity 58\nshot 11\nclick 案を捨てる\nclick 作品に戻る\nctrl S\nopen\nshot 12"
        ),
        Ok("narrow") => "sample 天窓海岸\nshot 15".to_string(),
        _ => "sample 天窓海岸\nshot 14".to_string(),
    };
    for line in script.lines().filter(|l| !l.is_empty()) {
        println!("{line}");
        let (op, value) = line.split_once(' ').unwrap_or((line, ""));
        match op {
            "sample" => {
                click(&mut h, "見本");
                h.run_steps(4);
                let menu =
                    if value == "天窓海岸" && std::env::var("WALK").as_deref() == Ok("narrow") {
                        "26-menu-narrow"
                    } else {
                        "26-menu"
                    };
                h.render()
                    .unwrap()
                    .save(out.join(format!("{menu}-ui.png")))
                    .unwrap();
                click(&mut h, value);
                wait(&mut h, |s| s.doc.is_some());
            }
            "new" => {
                click(&mut h, "新しい作品");
                h.event(Event::Text(value.into()));
                h.run_steps(4);
                click(&mut h, &format!("「{value}」を作成"));
                wait(&mut h, |s| s.doc.is_some());
                println!("PATH {}", doc(&h).path.display());
            }
            "click" => click(&mut h, value),
            "key" => key(&mut h, Key::from_name(value).unwrap()),
            "ctrl" => ctrl(&mut h, Key::from_name(value).unwrap()),
            "opacity" => {
                h.query_all_by_label("不透明度")
                    .find(|n| n.accesskit_node().role() == accesskit::Role::Slider)
                    .unwrap()
                    .set_value_accesskit(value.parse().unwrap());
                h.run_steps(5);
            }
            "color" => {
                h.query_all_by_label("色")
                    .find(|n| n.accesskit_node().role() == accesskit::Role::TextInput)
                    .unwrap()
                    .focus();
                h.step();
                ctrl(&mut h, Key::A);
                h.event(Event::Text(value.into()));
                h.step();
                key(&mut h, Key::Enter);
                println!("{:?}", doc(&h).displayed().workspace.brush.color);
            }
            "move" | "ink" => {
                let v: Vec<f32> = value
                    .split_whitespace()
                    .map(|s| s.parse().unwrap())
                    .collect();
                let d = doc(&h);
                let (w, ht) = d.displayed().size();
                let ws = &d.displayed().workspace;
                let pt = |xy: &[f32]| {
                    if op == "move" {
                        d.rect.center() + vec2(xy[0], xy[1]) * ws.zoom
                    } else {
                        d.rect.center()
                            + Vec2::from(ws.pan)
                            + vec2(xy[0] - w as f32 / 2., xy[1] - ht as f32 / 2.) * ws.zoom
                    }
                };
                let mut points: Vec<_> = v.as_chunks::<2>().0.iter().map(|xy| pt(xy)).collect();
                if op == "move" {
                    points.insert(0, d.rect.center());
                }
                h.hover_at(points[0]);
                h.step();
                h.drag_at(points[0]);
                h.step();
                for p in &points[1..] {
                    h.hover_at(*p);
                    h.step();
                }
                h.drop_at(*points.last().unwrap());
                h.run_steps(4);
            }
            "shot" | "stage" => {
                idle(&mut h);
                if doc(&h).screen_id() == "compare" {
                    assert!(
                        doc(&h)
                            .displayed()
                            .items(theo_core::Kind::Variant)
                            .any(|v| doc(&h)
                                .displayed()
                                .variant(v.id)
                                .is_ok_and(|v| !v.batch.ops.is_empty()))
                    );
                    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
                }
                h.hover_at(pos2(1., 1.));
                h.run_steps(4);
                h.render()
                    .unwrap()
                    .save(out.join(format!("{value}-ui.png")))
                    .unwrap();
                let d = doc(&h);
                if op == "stage" {
                    assert!(d.error.is_empty(), "{}", d.error);
                }
                if value == "15" {
                    assert!(
                        d.rect.left() >= 71. && d.rect.right() <= 645.,
                        "{:?}",
                        d.rect
                    );
                }
                let p = d.displayed();
                println!(
                    "{:?} {:?} {} {} {:?}",
                    d.rect,
                    p.size(),
                    p.workspace.zoom,
                    d.error,
                    p.workspace.brush.color
                );
                let gpu = h.state().gpu.as_ref().unwrap();
                let rgba = gpu.renderer.frame(p, p.workspace.time).unwrap();
                let (w, ht) = p.size();
                let mut enc = png::Encoder::new(
                    fs::File::create(out.join(format!("{value}.png"))).unwrap(),
                    w,
                    ht,
                );
                enc.set_color(png::ColorType::Rgba);
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
                if op == "stage" {
                    continue;
                }
                let device = &gpu.state.device;
                let tex = gpu
                    .renderer
                    .screen_quality(p, p.selected_stage(), p.workspace.time.into(), true)
                    .unwrap();
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: rgba.len() as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let mut enc = device.create_command_encoder(&Default::default());
                enc.copy_texture_to_buffer(
                    tex.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout {
                            bytes_per_row: Some(p.size().0 * 4),
                            ..Default::default()
                        },
                    },
                    tex.size(),
                );
                gpu.state.queue.submit([enc.finish()]);
                buf.slice(..).map_async(wgpu::MapMode::Read, |s| s.unwrap());
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
                let pixels = buf.slice(..).get_mapped_range().unwrap();
                assert!(pixels[..] == rgba, "画面と仕上げが異なる");
                if let Some(exe) = std::env::var_os("WALK_CLI") {
                    let file = path.join(format!("{value}.png"));
                    assert!(
                        Command::new(exe)
                            .arg("render")
                            .arg(&d.path)
                            .arg("--time")
                            .arg(p.workspace.time.to_string())
                            .arg("--out")
                            .arg(&file)
                            .status()
                            .unwrap()
                            .success()
                    );
                    let mut png =
                        png::Decoder::new(std::io::BufReader::new(fs::File::open(file).unwrap()))
                            .read_info()
                            .unwrap();
                    let mut bytes = vec![0; rgba.len()];
                    png.next_frame(&mut bytes).unwrap();
                    println!(
                        "CLI {value} 違うバイト数 {}",
                        rgba.iter().zip(&bytes).filter(|(a, b)| *a != *b).count()
                    );
                    assert!(rgba == bytes);
                }
            }
            "open" => {
                idle(&mut h);
                assert!(
                    doc(&h)
                        .displayed()
                        .items(theo_core::Kind::Variant)
                        .next()
                        .is_none()
                );
                let before = doc(&h).displayed();
                let time = before.workspace.time;
                let saved = h
                    .state()
                    .gpu
                    .as_ref()
                    .unwrap()
                    .renderer
                    .frame(before, time)
                    .unwrap();
                let dir = doc(&h).path.clone();
                let label = format!("『{}』を開く", doc(&h).displayed().name);
                click(&mut h, "‹ 作品一覧");
                wait(&mut h, |s| {
                    s.doc.is_none() && s.recent.iter().any(|r| r.preview.is_some())
                });
                let list = if std::env::var("WALK").as_deref() == Ok("night") {
                    "22-list"
                } else {
                    "25-list"
                };
                h.render()
                    .unwrap()
                    .save(out.join(format!("{list}-ui.png")))
                    .unwrap();
                click(&mut h, &label);
                wait(&mut h, |s| s.doc.is_some());
                assert_eq!(dir, doc(&h).path);
                let first = if list == "22-list" {
                    "29-night"
                } else {
                    "30-birds"
                };
                h.render()
                    .unwrap()
                    .save(out.join(format!("{first}-opening-ui.png")))
                    .unwrap();
                wait(&mut h, |s| {
                    s.doc
                        .as_ref()
                        .is_some_and(|d| d.thumbs.images.len() == d.editor.project().layers().len())
                });
                let reopened = doc(&h).displayed();
                assert_eq!(reopened.workspace.time, time);
                let actual = h
                    .state()
                    .gpu
                    .as_ref()
                    .unwrap()
                    .renderer
                    .frame(reopened, time)
                    .unwrap();
                assert!(saved == actual, "開き直すと絵が変わった");
            }
            _ => panic!("{line}"),
        }
    }
}

#[test]
fn mixed_selection_cancel_and_order() {
    let mut h = ready();
    click(&mut h, "追加");
    click(&mut h, "球");
    let initial = doc(&h).selection();
    assert_eq!(initial[0].0, theo_core::Kind::Object);
    let ws = doc(&h).displayed().workspace.clone();
    click(&mut h, "案を比べる");
    click(&mut h, "別の案を作る");
    click(&mut h, "案を捨てる");
    click(&mut h, "作品に戻る");
    assert_eq!(doc(&h).selection(), initial);
    assert_eq!(doc(&h).screen_id(), "scene");
    key(&mut h, Key::B);
    key(&mut h, Key::W);
    assert_eq!(doc(&h).selection(), initial);
    key(&mut h, Key::B);
    let c = doc(&h).rect.center();
    h.hover_at(c);
    h.step();
    h.drag_at(c);
    h.step();
    h.hover_at(c + vec2(35., 8.));
    h.step();
    key(&mut h, Key::Escape);
    h.drop_at(c + vec2(35., 8.));
    h.run_steps(4);
    assert_eq!(doc(&h).displayed().layers().len(), 2);
    stroke(&mut h);
    let l = doc(&h).displayed().layers();
    assert!(matches!(&l[2].content,theo_core::Content::Vector(v) if v.len()==1));
    let a = h.get_by_label("線と形").rect().center();
    let b = h.get_by_label("3D").rect().center_bottom() - vec2(0., 4.);
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.run_steps(4);
    assert_eq!(
        doc(&h).displayed().layers()[2].content,
        theo_core::Content::Scene3D
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(
        doc(&h).displayed().layers()[1].content,
        theo_core::Content::Scene3D
    );
    let after = &doc(&h).displayed().workspace;
    assert_eq!(
        (after.time, after.pan, after.zoom),
        (ws.time, ws.pan, ws.zoom)
    );
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).displayed().layers().len(), 2);
}

#[test]
fn add_above_scene_and_return_to_object() {
    for button in ["レイヤーを追加", "＋ 線や形を描く"] {
        let mut h = ready();
        click(&mut h, "追加");
        click(&mut h, "球");
        let object = doc(&h).selection();
        assert_eq!(object[0].0, theo_core::Kind::Object);
        key(&mut h, Key::B);
        click(&mut h, "レイヤー1");
        key(&mut h, Key::W);
        assert_eq!(doc(&h).selection(), object);
        assert_eq!(doc(&h).selected_index(), 0);
        click(&mut h, "＋ 追加");
        click(&mut h, button);
        assert_eq!(doc(&h).screen_id(), "canvas");
        assert_eq!(doc(&h).selected_index(), 2);
        assert_eq!(
            doc(&h).displayed().layers()[1].content,
            theo_core::Content::Scene3D
        );
        let before = doc(&h).editor.project().clone();
        stroke(&mut h);
        let after = doc(&h).editor.project();
        assert!(!before.same_art(after));
        assert_eq!(after.layers().len(), 3);
        assert!(after.layers()[0].tiles().is_empty());
        key(&mut h, Key::W);
        assert_eq!(doc(&h).selection(), object);
    }
}
