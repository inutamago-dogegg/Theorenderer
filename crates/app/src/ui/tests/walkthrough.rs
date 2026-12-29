use super::*;

#[test]
#[ignore = "画面と作品を記録する"]
fn walkthrough() {
    run_picture(None);
}

#[test]
#[ignore = "操作の詰まりを探す時だけ、手で流す"]
fn final_picture_pearl() {
    run_picture(Some((
        "pearl",
        include_str!("../../../../../tests/pearl.txt"),
    )));
}

#[test]
#[ignore = "操作の詰まりを探す時だけ、手で流す"]
fn final_picture_cat() {
    run_picture(Some(("cat", include_str!("../../../../../tests/cat.txt"))));
}

fn run_picture(work: Option<(&str, &str)>) {
    let path = root();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .with_step_dt(1. / 30.)
        .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
            state.clone(),
        ))
        .with_size(
            if work.is_none() && std::env::var("WALK").as_deref() == Ok("narrow") {
                vec2(820., 720.)
            } else {
                vec2(1280., 800.)
            },
        )
        .with_theme(Theme::Light)
        .with_context_setup(style)
        .build_ui_state(
            studio_ui,
            Studio::new(path.join("config"), path.join("projects"), Some(state)),
        );
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(if work.is_some() {
        "../../target/walkthrough"
    } else {
        "../../target/screens/core"
    });
    fs::create_dir_all(&out).unwrap();
    let mut start_frame = None;
    let mut moving_frame = None;
    let mut timeline_frame = None;
    let mut dark: Option<Project> = None;
    let script = if let Some((_, input)) = work {
        input.to_owned()
    } else {
        match std::env::var("WALK").as_deref() {
            Ok("night") => format!(
                "{}{}",
                include_str!("../../../../../tests/night.txt"),
                "click 案を比べる\nclick 別の案を作る\nopacity 58\nshot 07\nclick 捨てる\nclick 作品に戻る\nctrl S\nopen\nshot 08"
            ),
            Ok("birds") => format!(
                "{}{}",
                include_str!("../../../../../tests/birds.txt"),
                "click 案を比べる\nclick 別の案を作る\nopacity 58\nshot 11\nclick 捨てる\nclick 作品に戻る\nctrl S\nopen\nshot 12"
            ),
            Ok("narrow") => "sample 天窓海岸\nshot 15".to_string(),
            _ => "sample 天窓海岸\nshot 14".to_string(),
        }
    };
    for line in script.lines().filter(|l| !l.is_empty()) {
        println!("{line}");
        let started = Instant::now();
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
                drain(&h);
                h.render()
                    .unwrap()
                    .save(out.join(format!("{menu}-ui.png")))
                    .unwrap();
                click(&mut h, value);
                wait(&mut h, |s| s.doc.is_some());
            }
            "new" => {
                h.state_mut().capture_location = true;
                click(&mut h, "新しい作品");
                h.event(Event::Text(value.into()));
                h.hover_at(pos2(1., 1.));
                h.run_steps(4);
                if let Some((name, _)) = work {
                    h.get_by_label("作品");
                    drain(&h);
                    h.render()
                        .unwrap()
                        .save(out.join(format!("{name}-00-create-ui.png")))
                        .unwrap();
                }
                click(&mut h, &format!("「{value}」を作成"));
                wait(&mut h, |s| s.doc.is_some());
                println!("PATH {}", doc(&h).path.display());
            }
            "click" if value == "捨てる" => {
                let id = doc(&h)
                    .editor
                    .project()
                    .items(theo_core::Kind::Variant)
                    .next()
                    .unwrap()
                    .id;
                h.get_by_label(&format!("案 {}", id.1)).click_secondary();
                h.step();
                click(&mut h, value);
            }
            "click" => click(&mut h, value),
            "key" => key(&mut h, Key::from_name(value).unwrap()),
            "ctrl" => ctrl(&mut h, Key::from_name(value).unwrap()),
            "animate" | "revise" | "lower" => {
                let revising = op != "animate";
                let object = value == "高さ";
                let d = doc(&h);
                let p = d.editor.project();
                assert_eq!(
                    p.items(theo_core::Kind::Object).count(),
                    usize::from(object)
                );
                let target = if object {
                    d.selection()[0].at("position.y")
                } else {
                    let base = dark.as_ref().unwrap().layers();
                    assert!(p.layers().starts_with(base), "光を描く前の猫が変わった");
                    assert_eq!(p.layers().len(), base.len() + 1);
                    assert_eq!(d.selected_index(), base.len(), "目の光だけを動かす");
                    p.layers()[d.selected_index()].uid().at("opacity")
                };
                if revising {
                    assert_eq!(p.keys(&target).len(), 2);
                } else {
                    click(&mut h, &format!("{value}をここから記録"));
                    assert_eq!(doc(&h).editor.project().keys(&target).len(), 1);
                }
                key(&mut h, Key::End);
                let at = if object {
                    h.get_by_label("高さ").rect().center()
                } else {
                    h.get_by_label("不透明度を今の値で固定して全キーを削除")
                        .rect()
                        .left_center()
                        - vec2(24., 0.)
                };
                let dx = match (object, revising) {
                    (true, false) => 20.,
                    (false, false) => -64.,
                    (true, true) if op == "lower" => -8.,
                    (true, true) => -10.,
                    (false, true) => -260.,
                };
                let before = doc(&h).editor.project().clone();
                super::motion::drag(&mut h, at, at + vec2(dx, 0.));
                let after = doc(&h).editor.project().clone();
                let keys = after.keys(&target);
                assert_eq!(keys.len(), 2);
                assert_eq!(keys[0].time.seconds(), 0.);
                assert_eq!(keys[1].time.seconds(), before.workspace.time);
                let from = keys[0].value.number().unwrap();
                let to = keys[1].value.number().unwrap();
                assert!(if object { to > from } else { to < from });
                if revising {
                    assert_eq!(keys[0], before.keys(&target)[0]);
                    if object {
                        assert!(to < before.keys(&target)[1].value.number().unwrap());
                    } else {
                        assert_eq!(to, 0.);
                    }
                }
                ctrl(&mut h, Key::Z);
                let undone = doc(&h).editor.project();
                assert_eq!(undone.keys(&target), before.keys(&target));
                assert!(
                    undone.layers() == before.layers(),
                    "終点を戻すと絵が変わった"
                );
                ctrl(&mut h, Key::Y);
                assert!(
                    after.same_art(doc(&h).editor.project()),
                    "動きをやり直せない"
                );
                key(&mut h, Key::Home);
                click(&mut h, "全体を表示");
            }
            "play" | "middle" => {
                let before = doc(&h).displayed().workspace.time;
                key(&mut h, Key::Space);
                assert!(doc(&h).state.playing);
                h.run_steps(if op == "middle" { 92 } else { 24 });
                key(&mut h, Key::Space);
                assert!(!doc(&h).state.playing);
                let stopped = doc(&h).displayed().workspace.time;
                assert!(stopped > before);
                if op == "middle" {
                    assert!((2.5..3.5).contains(&stopped), "{stopped}");
                }
            }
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
                let before = work.map(|_| doc(&h).editor.project().clone());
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
                if let Some(before) = before {
                    assert!(
                        !before.same_art(doc(&h).editor.project()),
                        "描けなかった入力 {line}"
                    );
                }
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
                drain(&h);
                let screen = h.render().unwrap();
                screen.save(out.join(format!("{value}-ui.png"))).unwrap();
                if matches!(value, "pearl-34-start" | "pearl-35-moving" | "pearl-36-end") {
                    click(&mut h, "追加するレイヤーを選ぶ");
                    let text = h.get_by_label("文字を重ねる").rect();
                    let cel = h.get_by_label("このコマだけ描く").rect();
                    assert!(text.y_range().contains(cel.center().y), "{text:?} {cel:?}");
                    assert!(text.right() <= cel.left());
                    click(&mut h, "追加するレイヤーを選ぶ");
                }
                if matches!(
                    value,
                    "pearl-19-moving" | "pearl-27-moving" | "pearl-35-moving"
                ) {
                    // 真珠の下半分に青い位置ガイドが重なっていない。
                    let center = screen.get_pixel(539, 326).0;
                    assert!(center[0] > 180, "{center:?}");
                }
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
                if value == "pearl-20-end" {
                    let ball = p.items(theo_core::Kind::Object).next().unwrap().id;
                    let height = p.keys(&ball.at("position.y"))[1].value.number().unwrap();
                    assert!((0.5..1.4).contains(&height), "{height}");
                }
                if value == "cat-01-dark" {
                    dark = Some(p.clone());
                }
                // 画面で作った下絵と動きを、前回の写しを上書きせずに残す。
                if work.is_some()
                    && (value.contains("-01-")
                        || value == "pearl-09-height"
                        || value.contains("-17-")
                        || value.contains("-25-")
                        || value.contains("-33-")
                        || value.contains("-41-")
                        || value.ends_with("-end"))
                {
                    for n in 1.. {
                        let dir = out.join(format!("{value}-v{n}"));
                        if dir.exists() {
                            if storage::open(&dir).is_ok_and(|old| old.same_art(p)) {
                                break;
                            }
                            continue;
                        }
                        storage::Writer::new(dir.clone())
                            .submit(p, Mode::Create)
                            .recv()
                            .unwrap()
                            .unwrap();
                        assert!(storage::open(&dir).unwrap().same_art(p));
                        break;
                    }
                }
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
                if value.ends_with("-timeline") {
                    timeline_frame = Some(rgba.clone());
                } else if value.ends_with("-45-end") {
                    assert!(
                        timeline_frame.take().as_ref() == Some(&rgba),
                        "時間欄を閉じると末尾の絵が変わった"
                    );
                }
                if matches!(value, "cat-12-end" | "cat-20-end") {
                    let base = gpu.renderer.frame(dark.as_ref().unwrap(), 0.).unwrap();
                    assert!(rgba == base, "消灯後に目の光が残ったか、下絵が変わった");
                }
                let (w, ht) = p.size();
                let mut enc = png::Encoder::new(
                    fs::File::create(out.join(format!("{value}.png"))).unwrap(),
                    w,
                    ht,
                );
                enc.set_color(png::ColorType::Rgba);
                enc.write_header().unwrap().write_image_data(&rgba).unwrap();
                if op == "stage" {
                    if value.ends_with("-return") {
                        assert!(
                            start_frame.as_ref() == Some(&rgba),
                            "再開後に最初の絵が変わった"
                        );
                    } else if value.ends_with("-start") {
                        start_frame = Some(rgba);
                    } else if value.ends_with("-moving") || value.ends_with("-end") {
                        assert!(
                            start_frame.as_ref().is_some_and(|first| *first != rgba),
                            "{value} で絵が動いていない"
                        );
                        if value.ends_with("-moving") {
                            moving_frame = Some(rgba);
                        } else {
                            assert!(
                                moving_frame.take().is_some_and(|mid| mid != rgba),
                                "再生途中と末尾が同じ絵になった"
                            );
                        }
                    }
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
                assert!(pixels[..] == rgba, "画面と原寸の絵が異なる");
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
                let saved_art = work.map(|_| before.clone());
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
                let list = if ["-21", "-29", "-37", "-46"]
                    .iter()
                    .any(|suffix| value.ends_with(*suffix))
                {
                    format!("{value}-list")
                } else if !value.is_empty() {
                    format!("{value}-13-list")
                } else if let Some((name, _)) = work {
                    format!("{name}-05-list")
                } else if std::env::var("WALK").as_deref() == Ok("night") {
                    "22-list".into()
                } else {
                    "25-list".into()
                };
                drain(&h);
                let gallery = h.render().unwrap();
                gallery.save(out.join(format!("{list}-ui.png"))).unwrap();
                if value == "pearl-21" {
                    // 一覧の空が白い穴に戻っていないか、窓の左寄りを見る。
                    let sky = gallery.get_pixel(245, 285).0;
                    assert!(sky[0] < 245 && sky[2] > 120, "{sky:?}");
                }

                click(&mut h, &label);
                wait(&mut h, |s| s.doc.is_some());
                assert_eq!(dir, doc(&h).path);
                let first = if let Some(name) = value.strip_suffix("-46") {
                    format!("{name}-47")
                } else if let Some(name) = value.strip_suffix("-37") {
                    format!("{name}-38")
                } else if let Some(name) = value.strip_suffix("-29") {
                    format!("{name}-30")
                } else if let Some(name) = value.strip_suffix("-21") {
                    format!("{name}-22")
                } else if !value.is_empty() {
                    format!("{value}-14")
                } else if let Some((name, _)) = work {
                    format!("{name}-06")
                } else if list == "22-list" {
                    "29-night".into()
                } else {
                    "30-birds".into()
                };
                drain(&h);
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
                if let Some(art) = saved_art {
                    assert!(art.same_art(reopened), "開き直すと層や動きが変わった");
                }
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
        if work.is_some() && !matches!(op, "stage" | "shot") {
            println!("{line} 試験の処理時間 {:?}", started.elapsed());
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
    let variant = doc(&h)
        .editor
        .project()
        .items(theo_core::Kind::Variant)
        .next()
        .unwrap()
        .id;
    h.run_steps(3);
    h.get_by_label(&format!("案 {}", variant.1))
        .click_secondary();
    h.run_steps(2);
    click(&mut h, "捨てる");
    assert!(doc(&h).editor.project().variant(variant).is_err());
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
    for button in ["レイヤーを追加", "＋ 線と形のレイヤー"] {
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
        click(&mut h, "追加するレイヤーを選ぶ");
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

#[test]
fn draw_over_new_ball_and_continue() {
    let mut h = ready();
    key(&mut h, Key::B);
    let line = doc(&h).selection();
    let brush = &mut h.state_mut().doc.as_mut().unwrap().editor.workspace().brush;
    brush.color = [255, 0, 0];
    brush.opacity = 255;
    brush.diameter = 6.;
    drawing::drag(&mut h, vec2(-45., 0.), vec2(45., 0.));
    key(&mut h, Key::W);
    click(&mut h, "追加");
    click(&mut h, "球");
    let ball = doc(&h).selection()[0];
    assert_eq!(ball.0, theo_core::Kind::Object);
    let renderer = render::Renderer::new().unwrap();
    let picture = |h: &H| renderer.frame(doc(h).displayed(), 0.).unwrap();
    let before = picture(&h);
    let center = 100 * 320 + 160;
    assert_eq!(before.as_chunks::<4>().0[center], [255, 0, 0, 255]);
    // 線のすぐ下には球の陰影があり、白紙のままではない。
    assert!((105..125).any(|y| {
        let [r, g, b, _] = before.as_chunks::<4>().0[y * 320 + 160];
        r < 255 && g < 255 && b < 255
    }));
    key(&mut h, Key::B);
    assert_eq!(doc(&h).selection(), line);
    drawing::drag(&mut h, vec2(0., 0.), vec2(0., 45.));
    let after = picture(&h);
    let ink = doc(&h).displayed().layer(line[0]).unwrap();
    assert!((104..125).any(|y| {
        let i = y * 320 + 160;
        let red = [255, 0, 0, 255];
        before.as_chunks::<4>().0[i] != red
            && after.as_chunks::<4>().0[i] == red
            && ink.pixel(160, y as u32) == red
    }));
    ctrl(&mut h, Key::Z);
    assert_eq!(picture(&h), before);
    ctrl(&mut h, Key::Z);
    assert_eq!(doc(&h).selection(), line);
    assert!(doc(&h).displayed().item(ball).is_err());
    assert_eq!(doc(&h).displayed().layers().len(), 1);
}

#[test]
fn one_picture_roundtrip() {
    use theo_core::{Kind, Value};
    let path = root();
    let state = p0::screen_state();
    let mut h = Harness::builder()
        .with_step_dt(1. / 30.)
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

    h.state_mut().capture_location = true;
    h.step();
    click(&mut h, "新しい作品");
    h.event(Event::Text("操作を試した絵".into()));
    h.state_mut().width = 320;
    h.state_mut().height = 180;
    h.run_steps(4);
    click(&mut h, "「操作を試した絵」を作成");
    wait(&mut h, |s| s.doc.is_some());
    let dir = doc(&h).path.clone();
    assert!(dir.starts_with(&path));
    assert_eq!(doc(&h).editor.project().size(), (320, 180));
    key(&mut h, Key::Num2);
    references::pasted(&mut h);
    click(&mut h, "見方を変える");
    click(&mut h, "左右に並べる");
    h.get_by_label("両方を測る");
    key(&mut h, Key::Escape);
    assert_eq!(doc(&h).screen_id(), "canvas");
    key(&mut h, Key::B);
    let blank = doc(&h).editor.project().clone();
    drawing::drag(&mut h, vec2(-150., 72.), vec2(150., 72.));
    assert!(!blank.same_art(doc(&h).editor.project()));
    assert!(!doc(&h).editor.project().layers()[0].tiles().is_empty());
    let line = doc(&h).selection()[0];
    key(&mut h, Key::W);
    click(&mut h, "追加");
    click(&mut h, "球");
    let ball = doc(&h).selection()[0];
    assert_eq!(ball.0, Kind::Object);
    assert!(doc(&h).error.is_empty(), "{}", doc(&h).error);
    let height = ball.at("position.y");
    click(&mut h, "タイムライン");
    click(&mut h, "高さをここから記録");
    for dx in [14., -10.] {
        for _ in 0..15 {
            h.key_press(Key::ArrowRight);
            h.step();
        }
        let at = h.get_by_label("高さ").rect().center();
        motion::drag(&mut h, at, at + vec2(dx, 0.));
    }
    key(&mut h, Key::End);
    key(&mut h, Key::ArrowLeft);
    let at = h.get_by_label("高さ").rect().center();
    motion::drag(&mut h, at, at + vec2(12., 0.));
    key(&mut h, Key::ArrowRight);
    let at = h.get_by_label("高さ").rect().center();
    motion::drag(&mut h, at, at + vec2(-17., 0.));
    let frames = |h: &H| {
        doc(h)
            .editor
            .project()
            .keys(&height)
            .iter()
            .map(|k| (k.time.seconds() * 30.).round() as i32)
            .collect::<Vec<_>>()
    };
    assert_eq!(frames(&h), [0, 15, 30, 178, 179]);
    let heights = |h: &H| {
        doc(h)
            .editor
            .project()
            .keys(&height)
            .iter()
            .map(|k| k.value.number().unwrap())
            .collect::<Vec<_>>()
    };
    let original = heights(&h);
    assert!(original[0] < original[1] && original[1] > original[2]);
    let middle = pos2(
        181. + (1280. - 199.) / 12.,
        h.get_by_label("保持").rect().bottom() + 36.,
    );
    motion::drag(&mut h, middle, middle);
    click(&mut h, "キーとポーズ");
    click(&mut h, "節目にする");
    h.set_size(vec2(860., 600.));
    h.step();
    let button = h.get_by_label("再生位置へ移す").rect();
    assert!(
        button.left() >= 0.
            && button.right() <= 860.
            && button.top() >= 0.
            && button.bottom() <= 600.
    );
    h.set_size(vec2(1280., 800.));
    h.step();
    settle(
        &mut h,
        "節目の名前",
        Rect::from_min_size(Pos2::ZERO, vec2(1280., 800.)),
        |h| {
            Rect::from_center_size(
                doc(h).state.motion.beat_label.expect("節目の名前"),
                Vec2::splat(1.),
            )
        },
    );
    let middle = doc(&h).state.motion.beat_label.expect("節目の名前");
    motion::drag(&mut h, middle, middle + vec2(36., 0.));
    assert_eq!(frames(&h), [0, 21, 36, 184, 185]);
    h.get_by_label("キーの編集に戻る");
    assert_eq!(heights(&h), original);
    assert!(doc(&h).editor.project().keys(&height)[1].accent.is_some());
    click(&mut h, "タイムラインを閉じる");
    key(&mut h, Key::B);
    let drawn = doc(&h).editor.project().clone();
    let line_index = doc(&h).selected_index();
    assert_eq!(line, drawn.layers()[line_index].uid());
    assert_eq!(doc(&h).selection()[0], line);
    click(&mut h, "案を比べる");
    click(&mut h, "別の案を作る");
    click(&mut h, "表示");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    let manual = doc(&h)
        .editor
        .project()
        .items(Kind::Variant)
        .next()
        .unwrap()
        .id;
    assert!(
        !doc(&h)
            .editor
            .project()
            .variant(manual)
            .unwrap()
            .overlay()
            .unwrap()
            .layers()[line_index]
            .visible
    );
    click(&mut h, "作品に戻る");

    let (tx, rx) = std::sync::mpsc::channel();
    h.state_mut().doc.as_mut().unwrap().state.compare.ask.fake =
        Some(Box::new(compare_ask_flow::Fake(rx, false)));
    click(&mut h, "AIに頼む");
    h.get_by_role(accesskit::Role::MultilineTextInput).click();
    h.run_steps(3);
    h.event(Event::Text("夕方の光に合わせて、線を淡くして".into()));
    h.run_steps(3);
    reveal(
        &mut h,
        "Codex に頼む",
        Rect::from_min_size(Pos2::ZERO, vec2(1280., 770.)),
    );
    click(&mut h, "Codex に頼む");
    wait(&mut h, |s| {
        s.doc.as_ref().unwrap().state.compare.ask.answer == "途中"
    });
    tx.send(()).unwrap();
    wait(&mut h, |s| {
        s.doc
            .as_ref()
            .unwrap()
            .editor
            .project()
            .items(Kind::Variant)
            .count()
            == 2
    });
    click(&mut h, "本編と並べる");
    wait(&mut h, |s| s.doc.as_ref().unwrap().state.compare.ready());
    h.get_by_label("レイヤー1　不透明度 60%");
    click(&mut h, "作品に戻る");
    assert_eq!(doc(&h).editor.project().layers(), drawn.layers());
    assert_eq!(doc(&h).editor.project().motion_keys(), drawn.motion_keys());
    click(&mut h, "書き出す");
    click(&mut h, "動画");
    h.get_by_label("186 枚");
    click(&mut h, "書き出す");
    let start = Instant::now();
    while doc(&h).export.label() == "書き出し中" {
        assert!(start.elapsed() < Duration::from_secs(600));
        std::thread::sleep(Duration::from_millis(50));
        h.step();
    }
    assert_eq!(doc(&h).export.label(), "書き出し完了");
    let movie = dir.join("書き出し/作品-001/作品.mp4");
    let at = h.get_by_label("書き出しの始まり").rect().center();
    motion::drag(&mut h, at, at + vec2(50., 0.));
    let at = h.get_by_label("書き出しの終わり").rect().center();
    motion::drag(&mut h, at, at - vec2(100., 0.));
    h.get_by_label("作品は6.2秒まであります");
    ctrl(&mut h, Key::S);
    idle(&mut h);
    let before = doc(&h).editor.project().clone();
    let range = before.selected_stage().at("exportRange");
    let Value::Vec2([start, end]) = before.read_value(&range).unwrap() else {
        panic!("書き出し範囲がありません");
    };
    assert!(start > 0. && start < end && end < 6.2);
    let frame = |h: &H, time| {
        h.state()
            .gpu
            .as_ref()
            .unwrap()
            .renderer
            .frame(doc(h).displayed(), time)
            .unwrap()
    };
    let video = theo_media::Video::open(&movie, Default::default()).unwrap();
    assert!((video.info.duration - 186. / 30.).abs() < 0.5 / 30.);
    drop(video);
    let times = [0., 21. / 30., 36. / 30., 185. / 30.];
    let pictures = times.map(|t| frame(&h, t));
    assert!(pictures[0] != pictures[1] && pictures[1] != pictures[2]);
    let penultimate = frame(&h, 184. / 30.);
    assert!(penultimate != pictures[3]);
    let folder = movie.parent().unwrap();
    assert!(
        image::open(folder.join("000185.png"))
            .unwrap()
            .into_rgba8()
            .as_raw()
            == &pictures[3]
    );
    assert!(!folder.join("000186.png").exists());
    let renderer = &h.state().gpu.as_ref().unwrap().renderer;
    let light = |id| {
        let overlay = before.variant(id).unwrap().overlay().unwrap();
        let pixels = renderer.frame(&overlay, times[1]).unwrap();
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u64::from(p[0]))
            .sum::<u64>()
    };
    let ai = before
        .items(Kind::Variant)
        .find(|v| v.id != manual)
        .unwrap()
        .id;
    // 球の陰は変わらないので、絵全体の明るさで線の濃さの順を比べる。
    let ink = pictures[1]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| u64::from(p[0]))
        .sum::<u64>();
    let faint = light(ai);
    assert!(ink < faint && faint < light(manual));
    let (w, height_px) = before.size();
    for (i, t) in times.into_iter().enumerate() {
        let decoded = theo_media::frame_at(&movie, t, &Default::default()).unwrap();
        assert_eq!(decoded.pixels.dimensions(), (w, height_px));
        // MP4の圧縮による色のずれを許し、動きが止まった動画や順序の逆転を検出する。
        let error_for = |picture: &Vec<u8>| rgb_error(&decoded.pixels, picture);
        let errors = pictures.each_ref().map(error_for);
        if i == 3 {
            assert!(
                errors[i] < error_for(&penultimate),
                "動画の末尾が一つ前の絵に近い"
            );
        }
        for (j, error) in errors.iter().enumerate() {
            if i != j {
                assert!(errors[i] < *error, "{t}秒の動画が別のコマに近い {errors:?}");
            }
        }
    }
    click(&mut h, "‹ 作品一覧");
    wait(&mut h, |s| {
        s.doc.is_none() && s.recent.iter().any(|r| r.preview.is_some())
    });
    click(&mut h, "『操作を試した絵』を開く");
    wait(&mut h, |s| s.doc.is_some());
    assert_eq!(doc(&h).path, dir);
    let after = doc(&h).editor.project();
    assert_eq!(after.read_value(&range), before.read_value(&range));
    assert_eq!(after.workspace.time, before.workspace.time);
    assert_eq!(after.motion_keys(), before.motion_keys());
    assert_eq!(after.items(Kind::Variant).count(), 2);
    for item in before.items(Kind::Variant) {
        assert_eq!(
            after.variant(item.id).unwrap(),
            before.variant(item.id).unwrap()
        );
    }
    assert!(after.same_art(&before));
    for (t, picture) in times.into_iter().zip(pictures) {
        assert!(frame(&h, t) == picture, "{t}秒の絵が変わった");
    }
    click(&mut h, "書き出す");
    click(&mut h, "連番");
    h.get_by_label("作品は6.2秒まであります");
    h.set_size(vec2(860., 600.));
    h.run_steps(4);
    click(&mut h, "作品の終わりに合わせる");
    assert_eq!(
        doc(&h).editor.project().read_value(&range).unwrap(),
        Value::Vec2([start, 186. / 30.])
    );
    let count = ((6.2 - start) * 30. - 1e-9).ceil() as u32;
    h.get_by_label(&format!("{count} 枚"));
}

pub(super) fn rgb_error(decoded: &image::RgbaImage, picture: &[u8]) -> u64 {
    decoded
        .pixels()
        .zip(picture.as_chunks::<4>().0)
        .map(|(a, b)| (0..3).map(|c| u64::from(a[c].abs_diff(b[c]))).sum::<u64>())
        .sum::<u64>()
}
