use super::*;
use std::io::Write as _;
use theo_core::Kind;

// 一手は一つのポインター操作、キーの組み合わせ、または一括入力。
struct Walk<'a> {
    h: H,
    log: &'a mut fs::File,
    dir: PathBuf,
    step: usize,
    presses: usize,
    keys: usize,
    previous: Option<image::RgbaImage>,
}

impl Walk<'_> {
    fn shot(&mut self, goal: &str, action: &str, presses: usize, keys: usize) {
        self.presses += presses;
        self.keys += keys;
        self.h.hover_at(pos2(1., 1.));
        self.h.step();
        drain(&self.h);
        let now = self.h.render().unwrap();
        let mut area = "全体".to_string();
        if let Some(last) = &self.previous {
            let (mut l, mut t, mut r, mut b) = (1280, 800, 0, 0);
            for (x, y, pixel) in now.enumerate_pixels() {
                if last.get_pixel(x, y) != pixel {
                    l = l.min(x);
                    t = t.min(y);
                    r = r.max(x);
                    b = b.max(y);
                }
            }
            area = if l > r {
                "変化なし".into()
            } else {
                format!("{l},{t}–{r},{b}")
            };
        }
        now.save(self.dir.join(format!("{:03}.png", self.step)))
            .unwrap();
        self.previous = Some(now);
        writeln!(
            self.log,
            "{}\t{}\t{goal}\t{action}\t{}\t{}\t{area}",
            self.dir.file_name().unwrap().to_string_lossy(),
            self.step,
            self.presses,
            self.keys
        )
        .unwrap();
        self.step += 1;
    }

    fn press(&mut self, goal: &str, label: &str) {
        click(&mut self.h, label);
        self.shot(goal, label, 1, 0);
    }
    fn key(&mut self, goal: &str, k: Key) {
        key(&mut self.h, k);
        self.shot(goal, &format!("{k:?}"), 0, 1);
    }
    fn input(&mut self, goal: &str, text: &str) {
        self.h.event(Event::Text(text.into()));
        self.h.step();
        self.shot(goal, text, 0, 1);
    }
    fn color(&mut self, hex: &str) {
        let rect = self
            .h
            .query_all_by_label("色")
            .find(|n| n.accesskit_node().role() == accesskit::Role::TextInput)
            .unwrap()
            .rect();
        motion::drag(
            &mut self.h,
            rect.right_center() - vec2(3., 0.),
            rect.left_center() + vec2(1., 0.),
        );
        self.shot("前の色番号を選ぶ", "色欄を右から左へドラッグ", 1, 0);
        self.input("色を替える", hex);
        self.key("色を決める", Key::Enter);
    }
    fn stroke(&mut self, goal: &str, points: &[(i32, i32)]) {
        let d = doc(&self.h);
        let ws = &d.displayed().workspace;
        let center = d.rect.center() + Vec2::from(ws.pan);
        let zoom = ws.zoom;
        let p = |(x, y)| center + vec2(x as f32 - 160., y as f32 - 90.) * zoom;
        let start = p(points[0]);
        self.h.hover_at(start);
        self.h.step();
        self.h.drag_at(start);
        self.h.step();
        for &xy in &points[1..] {
            self.h.hover_at(p(xy));
            self.h.step();
        }
        self.h.drop_at(p(*points.last().unwrap()));
        self.h.step();
        self.shot(goal, &format!("絵 {points:?}"), 1, 0);
    }
    fn disc(&mut self, goal: &str, from: (i32, i32), to: (i32, i32)) {
        self.key("円を描く", Key::O);
        self.stroke(goal, &[from, to]);
        self.press("内側まで塗る", "塗り");
        self.key("筆に戻る", Key::B);
    }
    fn water(&mut self) {
        self.color("101D36");
        self.key("夜空を囲む", Key::R);
        self.stroke("暗い水辺の地を作る", &[(5, 5), (315, 175)]);
        self.press("夜色で満たす", "塗り");
        self.key("岸を描く", Key::B);
        self.color("356584");
        self.stroke(
            "対岸の山を重ねる",
            &[
                (8, 98),
                (45, 74),
                (62, 81),
                (98, 65),
                (160, 94),
                (192, 83),
                (222, 94),
                (268, 74),
                (312, 90),
            ],
        );
        self.stroke(
            "岸の線を引く",
            &[(8, 101), (99, 98), (218, 102), (311, 100)],
        );
        for (x, y, w) in [
            (38, 117, 53),
            (126, 138, 39),
            (244, 123, 46),
            (61, 154, 45),
            (219, 159, 51),
        ] {
            self.stroke("さざ波を重ねる", &[(x, y), (x + w, y - 1)]);
        }
        self.color("F49A50");
        self.disc("岸に灯りを置く", (184, 68), (214, 98));
        self.press("揺れる光を分ける", "新しい層の種類");
        self.press("光だけを描く", "レイヤーを追加");
        self.color("FFEBAC");
        self.disc("灯りに芯を入れる", (190, 74), (208, 92));
        for (x, y, w) in [
            (182, 108, 32),
            (191, 117, 18),
            (176, 128, 40),
            (193, 140, 13),
            (185, 153, 27),
        ] {
            self.stroke("水面に光を重ねる", &[(x, y), (x + w, y)]);
        }
        self.animate(false);
    }
    fn orbit(&mut self) {
        self.press("立体を置く", "追加");
        self.press("惑星を置く", "球");
        self.key("手前に描く", Key::B);
        self.color("244262");
        self.stroke(
            "環の手前を描く",
            &[
                (64, 111),
                (58, 119),
                (71, 124),
                (113, 121),
                (170, 108),
                (229, 84),
                (261, 63),
                (254, 59),
            ],
        );
        self.stroke(
            "細い外環を重ねる",
            &[(67, 131), (112, 128), (183, 110), (244, 83), (273, 59)],
        );
        self.color("DB7546");
        for (x, y) in [(55, 49), (241, 126), (91, 66)] {
            self.stroke("星の横光", &[(x - 7, y), (x + 7, y)]);
            self.stroke("星の縦光", &[(x, y - 7), (x, y + 7)]);
        }
        self.key("立体へ戻る", Key::W);
        self.press("撮る位置を変える", "カメラ");
        self.animate(true);
    }
    fn animate(&mut self, camera: bool) {
        self.press("動きを付ける", "時間");
        self.press(
            "始点を決める",
            if camera {
                "高さをここから記録"
            } else {
                "不透明度をここから記録"
            },
        );
        self.key("終点へ移る", Key::End);
        let (at, dx, label) = if camera {
            (self.h.get_by_label("高さ").rect().center(), 20., "高さ")
        } else {
            (
                self.h
                    .get_by_label("不透明度を今の値で固定して全キーを削除")
                    .rect()
                    .left_center()
                    - vec2(24., 0.),
                -100.,
                "不透明度",
            )
        };
        motion::drag(&mut self.h, at, at + vec2(dx, 0.));
        self.shot("終点の見え方を決める", label, 1, 0);
        self.key("始めに戻る", Key::Home);
    }
}

impl Walk<'_> {
    fn words(&mut self) {
        self.key("資料を開く", Key::Num2);
        references::pasted(&mut self.h);
        self.shot("自作の夕景を置く", "画像を貼り付け", 0, 2);
        self.press("光の印象を書く", "言葉を添える");
        self.press("光を記録する", "光");
        self.text_area("資料の言葉");
        self.input("反射の形を残す", "夕方の光が水面で細く途切れる");
        self.press("後で見返す", "ここを残す");
        let note = doc(&self.h)
            .editor
            .project()
            .items(Kind::Note)
            .next()
            .unwrap();
        let theo_core::Value::Text(words) = &note.values["memo"] else {
            panic!("言葉がありません")
        };
        let request = format!("{words}。水面の線を淡くした案を見たい");
        self.key("絵に戻る", Key::Escape);
        self.key("波を描く", Key::B);
        self.color("4B597C");
        self.stroke(
            "遠い岸を描く",
            &[
                (9, 86),
                (51, 68),
                (85, 80),
                (124, 60),
                (170, 86),
                (260, 75),
                (310, 89),
            ],
        );
        for (x, y, w) in [
            (31, 100, 246),
            (67, 111, 131),
            (149, 124, 138),
            (25, 139, 154),
            (113, 155, 139),
        ] {
            self.stroke("波を重ねる", &[(x, y), (x + w / 2, y - 2), (x + w, y)]);
        }
        self.press("夕日を分ける", "新しい層の種類");
        self.press("光を描く", "レイヤーを追加");
        self.color("F49754");
        self.disc("夕日を置く", (192, 36), (232, 76));
        for (x, y, w) in [
            (193, 95, 42),
            (204, 106, 16),
            (188, 119, 38),
            (199, 134, 24),
            (183, 148, 55),
        ] {
            self.stroke("反射を途切れさせる", &[(x, y), (x + w, y)]);
        }
        // テスト用の通信先だけを差し替える。二つの変更が届く。
        let (tx, rx) = std::sync::mpsc::channel();
        self.h
            .state_mut()
            .doc
            .as_mut()
            .unwrap()
            .state
            .compare
            .ask
            .fake = Some(Box::new(compare_ask_flow::Fake(rx, true)));
        self.press("淡くしたい波を選ぶ", "レイヤー1");
        self.press("別案を作る", "AIに頼む");
        self.text_area("依頼欄");
        self.input("残した言葉で頼む", &request);
        reveal(
            &mut self.h,
            "Codex に頼む",
            Rect::from_min_size(Pos2::ZERO, vec2(1280., 770.)),
        );
        self.shot("依頼先を見る", "依頼欄をスクロール", 0, 0);
        click(&mut self.h, "Codex に頼む");
        wait(&mut self.h, |s| {
            s.doc.as_ref().unwrap().state.compare.ask.answer == "途中"
        });
        tx.send(()).unwrap();
        wait(&mut self.h, |s| {
            s.doc
                .as_ref()
                .unwrap()
                .editor
                .project()
                .items(Kind::Variant)
                .next()
                .is_some()
        });
        self.shot("返事を見る", "Codex に頼む", 1, 0);
        click(&mut self.h, "本編と並べる");
        wait(&mut self.h, |s| {
            s.doc.as_ref().unwrap().state.compare.ready()
        });
        self.shot("二案を見比べる", "本編と並べる", 1, 0);
        self.press("波の濃さだけ選ぶ", "レイヤー1　不透明度　100% → 60%");
        self.press("波を消さずに薄くする", "選んだ所を採る");
        self.press("絵を見直す", "作品に戻る");
    }
    fn text_area(&mut self, label: &str) {
        self.h
            .get_by_role(accesskit::Role::MultilineTextInput)
            .click();
        self.h.step();
        self.shot("書き込む", label, 1, 0);
    }
    fn export(&mut self, still: bool) {
        self.press("仕上がりを残す", "書き出す");
        if !still {
            self.press("動画にする", "動画（MP4）");
        }
        let label = if still {
            "一枚を書き出す"
        } else {
            "動画を書き出す"
        };
        click(&mut self.h, label);
        let start = Instant::now();
        while doc(&self.h).export.label() == "書き出し中" {
            assert!(start.elapsed() < Duration::from_secs(600));
            std::thread::yield_now();
            self.h.step();
        }
        self.shot("書き出した場所を見る", label, 1, 0);
        let d = doc(&self.h);
        let dir = d.path.join("書き出し/作品-001");
        let p = d.editor.project();
        let frame = |time| {
            self.h
                .state()
                .gpu
                .as_ref()
                .unwrap()
                .renderer
                .frame(p, time)
                .unwrap()
        };
        if still {
            let png = image::open(dir.join("000000.png")).unwrap().into_rgba8();
            let wave = &p.layers()[0];
            assert!(
                wave.visible
                    && wave.opacity == 153
                    && png.dimensions() == (320, 180)
                    && p.size() == (320, 180)
                    && png.into_raw() == frame(0.),
                "波を残して薄くした絵とPNGが違う"
            );
        } else {
            let times = [0., 179. / 30.];
            let frames = times.map(frame);
            let movie = dir.join("作品.mp4");
            for (i, t) in times.into_iter().enumerate() {
                let decoded = theo_media::frame_at(&movie, t, &Default::default())
                    .unwrap()
                    .pixels;
                let error = |expected: &[u8]| walkthrough::rgb_error(&decoded, expected);
                assert!(
                    decoded.dimensions() == (320, 180)
                        && p.size() == (320, 180)
                        && error(&frames[i]) < error(&frames[1 - i]),
                    "{t}秒の絵と動画が違う"
                );
            }
        }
    }
}

#[test]
#[ignore = "三通りの制作を一手ずつ撮影し、動画と一枚絵を読み直す"]
fn walk_three_pictures() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/walk");
    fs::create_dir_all(&out).unwrap();
    let mut log = fs::File::create(out.join("steps.tsv")).unwrap();
    writeln!(
        log,
        "道\t手\tしたい事\t押した物\t押した回数\tキー回数\t変化した範囲（左上–右下）"
    )
    .unwrap();
    let only = std::env::var("WALK").ok().and_then(|n| n.parse().ok());
    for route in (1..=3).filter(|n| only.is_none_or(|k: i32| k == *n)) {
        let state = p0::screen_state();
        let path = root();
        let mut studio = Studio::new(
            path.join("config"),
            path.join("projects"),
            Some(state.clone()),
        );
        studio.capture_location = true;
        let h = Harness::builder()
            .with_step_dt(1. / 30.)
            .renderer(egui_kittest::wgpu::WgpuTestRenderer::from_render_state(
                state.clone(),
            ))
            .with_size(vec2(1280., 800.))
            .with_theme(Theme::Light)
            .with_context_setup(style)
            .build_ui_state(studio_ui, studio);
        let dir = out.join(route.to_string());
        fs::create_dir_all(&dir).unwrap();
        let mut w = Walk {
            h,
            dir,
            log: &mut log,
            step: 0,
            presses: 0,
            keys: 0,
            previous: None,
        };
        w.shot("作品一覧を見る", "開始", 0, 0);
        click(&mut w.h, "新しい作品");
        wait(&mut w.h, |s| s.form.pending.is_none());
        w.shot("白紙から始める", "新しい作品", 1, 0);
        for (label, value) in [("幅（px）", "320"), ("高さ（px）", "180")] {
            w.press("寸法を選ぶ", label);
            w.input("寸法を入れる", value);
        }
        click(&mut w.h, "「作品1」を作成");
        wait(&mut w.h, |s| s.doc.is_some());
        w.shot("白紙を開く", "「作品1」を作成", 1, 0);
        match route {
            1 => w.water(),
            2 => w.orbit(),
            _ => w.words(),
        }
        w.export(route == 3);
    }
}
