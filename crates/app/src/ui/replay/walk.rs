//! 白紙から同じ一枚を保存、再開し、動画と静止画で照合する。
use super::*;
use std::io::Write;
use theo_core::{Kind, Value, placement};

#[derive(Debug, Clone, Copy)]
pub(super) enum Action {
    Stage(&'static str),
    Face,
    Pull(&'static str, f32, f32),
    Save,
    Reopen,
    Settings(bool),
    Output(bool),
    Settle,
    Photos,
    CaptionFocus,
}
use Action::*;

#[derive(Default)]
pub(super) struct State {
    stage: Option<Instant>,
    saved: Option<(Project, PathBuf, Vec<u8>)>,
    failed: Option<Instant>,
    count: u32,
}

fn evaluated(p: &Project) -> theo_core::Frame {
    let mut cache = theo_core::Cache::default();
    theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache).unwrap();
    cache.into_frame().unwrap()
}

fn depth(d: &Doc) -> Option<f64> {
    let f = evaluated(d.editor.project());
    let node = placement::generator(&f, *d.selection().first()?)?;
    Some(placement::number(&f, node, "faceDepth"))
}

pub(super) fn steps(v: &mut Vec<Step>) {
    v.extend([
        Walk(Stage("新しい作品")),
        AskSize(1280, 800),
        Walk(Settle),
        Click("新しい作品"),
        New,
        Click("ドット絵"),
        Click("「作品1」を作成"),
        ProjectName("作品1"),
        Check("320×240の白紙", |d| {
            let p = d.editor.project();
            p.size() == (320, 240) && p.layers().len() == 1 && p.layers()[0].tiles().is_empty()
        }),
        Walk(Stage("筆で描く")),
        Press(Key::B),
        Input(input::Action::Pen(0, 0)),
        Check("線が残る", |d| ink(d, 0)),
        Walk(Stage("文字を置く")),
        Click("layer-add-menu"),
        Click("文字を重ねる"),
        Walk(CaptionFocus),
        Text("空"),
        Click("文字を置く"),
        Check("文字のレイヤー", |d| {
            d.editor
                .project()
                .layers()
                .iter()
                .any(|l| matches!(l.values.get("text"),Some(Value::Text(t)) if t=="空"))
        }),
        Walk(Stage("箱を置く")),
        Press(Key::W),
        Click("追加"),
        Click("箱"),
        Check("箱を選択", |d| {
            d.screen_id() == "scene" && d.selection().first().is_some_and(|id| id.0 == Kind::Object)
        }),
        Walk(Stage("面を押し出す")),
        Click("設定"),
        Click("形"),
        Click("面を押し出す"),
        Walk(Face),
        Walk(Pull("押し出しの取っ手", 0., -16.)),
        Check("押し出した面", |d| depth(d).is_some_and(|n| n > 0.)),
        Press(Key::Z),
        Check("一度で面が戻る", |d| depth(d) == Some(0.)),
        Press(Key::Y),
        Check("やり直し", |d| depth(d).is_some_and(|n| n > 0.)),
        Press(Key::Escape),
        Click("配置"),
        Walk(Stage("高さに二つのキー")),
        Click("タイムライン"),
        Click("高さをここから記録"),
        Check("最初のキー", |d| {
            d.editor
                .project()
                .keys(&d.selection()[0].at("position.y"))
                .len()
                == 1
        }),
    ]);
    v.extend([Press(Key::ArrowRight); 15]);
    v.extend([
        Walk(Pull("高さ", 14., 0.)),
        Check("異なる高さを記録", |d| {
            let keys = d.editor.project().keys(&d.selection()[0].at("position.y"));
            keys.len() == 2
                && keys[0].time.seconds() == 0.
                && keys[1].time.seconds() == 0.5
                && keys[0].value != keys[1].value
        }),
        Click("タイムライン"),
        Press(Key::B),
        Walk(Stage("Ctrl+S")),
        Press(Key::S),
        Walk(Save),
        Walk(Stage("閉じて開き直す")),
        Click("‹ 作品一覧"),
        Home,
        Click("作品1"),
        ProjectName("作品1"),
        Walk(Reopen),
        Walk(Stage("動画を書き出す")),
        Click("書き出す"),
        Click("動画"),
        Walk(Settings(true)),
        Click("書き出す"),
        Walk(Output(true)),
        Walk(Stage("画面の寸法")),
        Shot("1280x800"),
        AskSize(860, 600),
        Walk(Settle),
        Shot("860x600"),
        Walk(Photos),
        Walk(Stage("PNGを書き出す")),
        Click("一枚"),
        Walk(Settings(false)),
        Click("書き出す"),
        Walk(Output(false)),
        Walk(Stage("終了")),
        Close,
    ]);
}

impl Run {
    pub(super) fn walk_tick(&mut self, s: &mut Studio, c: &Context) {
        self.walk.stage.get_or_insert_with(Instant::now);
        if let Some(at) = self.walk.failed {
            if self.path("failure.ok").exists() || at.elapsed() > Duration::from_secs(3) {
                std::process::exit(1);
            }
            c.request_repaint();
            return;
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert!(!self.path("timeout").exists(), "時間切れ");
            let gpu = s.gpu.as_ref().expect("GPUがありません");
            if matches!(self.steps.front(), Some(Home)) {
                assert!(
                    matches!(
                        gpu.state.adapter.get_info().device_type,
                        wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
                    ),
                    "GPUがありません"
                );
            }
            self.advance(s, c);
        }));
        if result.is_err() {
            self.walk.failed = Some(Instant::now());
            let file = self.path("failure.png");
            c.request_screenshot(move |image| {
                let pixels: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
                if image::save_buffer(
                    &file,
                    &pixels,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                )
                .is_ok()
                {
                    let _ = fs::write(file.with_extension("ok"), "");
                }
            });
            c.request_repaint();
        }
    }

    pub(super) fn walk_step(&mut self, action: Action, s: &Studio, c: &Context) -> bool {
        let doc = || s.doc.as_ref().unwrap();
        match action {
            Stage(name) => {
                let elapsed = self.walk.stage.replace(Instant::now()).unwrap().elapsed();
                let mut log = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(self.path("log"))
                    .unwrap();
                writeln!(log, "{name}\t{}", elapsed.as_millis()).unwrap();
            }
            Settle => self.queue.extend([vec![], vec![], vec![]]),
            CaptionFocus => {
                return c.data_mut(|data| {
                    data.get_temp::<(&'static str, String)>(Id::unique("input-field"))
                        .is_some_and(|(name, _)| name == "文字を重ねる入力欄")
                });
            }
            Photos => {
                for (name, size) in [("1280x800.png", (1280, 800)), ("860x600.png", (860, 600))] {
                    assert_eq!(image::image_dimensions(self.path(name)).unwrap(), size);
                }
            }
            Face => {
                let d = doc();
                let id = d.selection()[0];
                let f = evaluated(d.displayed());
                let Some(scene) = d.state.scene.current_scene(f.render_stamp()) else {
                    return false;
                };
                let Some((pos, _)) = scene
                    .projected_triangles(id)
                    .filter_map(|[a, b, h]| {
                        let p = (a + b + h) / 3.;
                        let at = d.rect.center() + vec2(p.x, -p.y) * d.rect.size() * 0.5;
                        (p.abs().max_element() < 0.9
                            && scene
                                .pick_face(id, 0.5 + p.x * 0.5, 0.5 - p.y * 0.5)
                                .is_some())
                        .then_some((at, (b - a).perp_dot(h - a).abs()))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                else {
                    return false;
                };
                self.drag(pos, pos, PointerButton::Primary);
            }
            Pull(name, x, y) => {
                let Some(pos) = click_position(c, name, s.doc.as_ref()) else {
                    return false;
                };
                if c.pointer_hover_pos() != Some(pos) {
                    self.queue.push_back(vec![Event::PointerMoved(pos)]);
                    return false;
                }
                self.drag(pos, pos + vec2(x, y), PointerButton::Primary);
            }
            Save | Reopen => {
                let d = doc();
                if !ready(d) || d.refresh {
                    return false;
                }
                let p = d.editor.project();
                let Some(pixels) = s
                    .gpu
                    .as_ref()
                    .unwrap()
                    .renderer
                    .try_frame(d.displayed(), p.workspace.time)
                else {
                    return false;
                };
                let pixels = pixels.unwrap();
                assert_eq!(p.workspace.time, 0.5);
                if matches!(action, Save) {
                    self.walk.saved = Some((p.clone(), d.path.clone(), pixels));
                } else {
                    let (old, path, expected) = self.walk.saved.as_ref().unwrap();
                    compare_pixels("再開", expected, &pixels, false);
                    assert!(old.same_art(p) && *path == d.path);
                }
            }
            Settings(movie) => {
                let Some((size, fps, count)) = doc().export.walk_settings(movie) else {
                    return false;
                };
                println!("設定 {size:?} {fps} fps {count}枚");
                assert_eq!(
                    (size, fps, count),
                    ((320, 240), 30, if movie { 180 } else { 1 })
                );
                self.walk.count = count;
            }
            Output(movie) => {
                let d = doc();
                assert_ne!(d.export.label(), "書き出し中断");
                let folder = d.path.join(if movie {
                    "書き出し/作品-001"
                } else {
                    "書き出し/作品-002"
                });
                if d.export.label() != "書き出し完了" || !folder.is_dir() {
                    return false;
                }
                let (_, _, expected) = self.walk.saved.as_ref().unwrap();
                let png = theo_media::picture(
                    &folder.join(if movie { "000015.png" } else { "作品1.png" }),
                    &Default::default(),
                )
                .unwrap();
                assert_eq!(png.pixels.dimensions(), (320, 240));
                compare_pixels("PNG", expected, png.pixels.as_raw(), false);
                let files = fs::read_dir(&folder)
                    .unwrap()
                    .flatten()
                    .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
                    .count();
                println!("PNG 320×240 {files}枚");
                assert_eq!(files, self.walk.count as usize);
                if movie {
                    let mut video =
                        theo_media::Video::open(&folder.join("作品.mp4"), Default::default())
                            .unwrap();
                    assert_eq!((video.info.width, video.info.height), (320, 240));
                    assert!(
                        (video.info.fps - 30.).abs() < 0.01
                            && (video.info.duration - 6.).abs() < 0.5 / 30.
                    );
                    let first =
                        theo_media::picture(&folder.join("000000.png"), &Default::default())
                            .unwrap();
                    assert!(
                        first.pixels.as_raw() != expected,
                        "先頭から絵が動いていません"
                    );
                    let mut count = 0;
                    while let Some(frame) = video.next_frame().unwrap() {
                        assert_eq!(frame.pixels.dimensions(), (320, 240));
                        if count == 0 || count == 15 {
                            let (same, other) = if count == 0 {
                                (first.pixels.as_raw(), expected)
                            } else {
                                (expected, first.pixels.as_raw())
                            };
                            let error = |picture: &[u8]| {
                                frame
                                    .pixels
                                    .as_raw()
                                    .iter()
                                    .zip(picture)
                                    .map(|(a, b)| u64::from(a.abs_diff(*b)))
                                    .sum::<u64>()
                            };
                            assert!(error(same) < error(other), "動画の動きが違います");
                        }
                        if count == 15 {
                            assert!((frame.seconds - 0.5).abs() < 0.5 / 30.);
                            compare_pixels("動画", expected, frame.pixels.as_raw(), true);
                        }
                        count += 1;
                    }
                    println!("動画 320×240 {count}枚");
                    assert_eq!(count, self.walk.count);
                }
            }
        }
        true
    }
}

fn compare_pixels(label: &str, expected: &[u8], actual: &[u8], movie: bool) {
    assert_eq!(expected.len(), actual.len());
    let mut sum = 0u64;
    let mut max = 0;
    for (a, b) in expected.iter().zip(actual) {
        let delta = a.abs_diff(*b);
        sum += u64::from(delta);
        max = max.max(delta);
    }
    let mean = sum as f64 / expected.len() as f64;
    println!("{label} 画素差 平均 {mean:.5} 最大 {max}");
    assert!(
        if movie { mean <= 2.0 } else { max == 0 },
        "{label}の画素が違います"
    );
}
