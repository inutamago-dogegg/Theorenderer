//! 制作の途中でよく使う操作を、窓の中で一度ずつ通す。
use super::*;
use crate::ui::samples;
use theo_core::{Content, Kind, Value};

pub(super) fn material(name: &str) -> Vec<u8> {
    match name {
        "夕景.psd" => samples::evening(false),
        "歩く.glb" => samples::rig_glb(false, true),
        "人.glb" => samples::figure_glb(),
        "花.png" => samples::sheet(),
        "夕方の空.png" => evening_sky(640, 360),
        // カメラの写真と同じくらい大きく、作品とは縦横の比が違う。
        "夕方の写真.png" => evening_sky(3000, 2000),
        "壊れた夜.mov" => b"broken".to_vec(),
        "波.wav" => samples::tone(),
        _ => motion::material(name),
    }
}
/// 作り方を聞く資料。暗い上から明るい下への空と、にじむ太陽と、山の影。
fn evening_sky(w: u32, h: u32) -> Vec<u8> {
    let picture = image::RgbImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as f32 * 640. / w as f32, y as f32 * 360. / h as f32);
        let ridge = 270. + 24. * (x / 70.).sin() + 14. * (x / 31.).cos();
        if y > ridge {
            return image::Rgb([24, 22, 44]);
        }
        let t = y / 360.;
        let glow = (-((x - 430.).hypot(y - 210.) / 60.).powi(2)).exp();
        let mix = |top: f32, low: f32, sun: f32| {
            let sky = top + (low - top) * t;
            (sky + (sun - sky) * glow).clamp(0., 255.) as u8
        };
        image::Rgb([
            mix(28., 246., 255.),
            mix(30., 140., 236.),
            mix(84., 96., 190.),
        ])
    });
    let mut out = std::io::Cursor::new(vec![]);
    picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
/// 作品から書き出した物を、名前の終わりで探す。
pub(super) fn exported(work: &std::path::Path, end: &str) -> Option<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(work.join("書き出し"))
        .unwrap()
        .flat_map(|dir| fs::read_dir(dir.unwrap().path()).unwrap())
        .map(|f| f.unwrap().path())
        .filter(|f| f.to_string_lossy().ends_with(end))
        .collect();
    found.sort();
    found.pop()
}
fn painted(d: &Doc, x: u32, y: u32) -> bool {
    let i = d.selected_index();
    d.editor.project().layers()[i].pixel(x, y)[3] > 0
}
fn layer(d: &Doc, name: &str) -> bool {
    d.editor.project().layers().iter().any(|l| l.name == name)
}

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        AskSize(1280, 800),
        Click("hex"),
        Press(Key::A),
        Text("D8502E"),
        Press(Key::Enter),
        Color("D8502E"),
        Line((-300, -200), (300, -200)),
        Check("線を描く", |d| ready(d) && painted(d, 800, 340)),
        Shot("start"),
        // 囲んだ所だけ下へ移す。
        Press(Key::Q),
        Line((-400, -300), (0, -100)),
        Tap("移す"),
        Line((-200, -200), (-200, 100)),
        Shot("move"),
        Press(Key::Enter),
        Check("囲んだ所だけ移る", |d| {
            ready(d) && painted(d, 800, 640) && !painted(d, 800, 340) && painted(d, 1100, 340)
        }),
        // 同じ囲みのまま、傾け、遠近を付け、曲げる。
        Tap("傾ける"),
        Line((-200, 100), (-160, 100)),
        Tap("遠近変形"),
        Line((-160, 100), (-130, 100)),
        Tap("曲げる"),
        Line((-160, 100), (-160, 160)),
        Shot("warp"),
        Press(Key::Enter),
        Check("形を変える", |d| ready(d) && !d.previewing()),
        Tap("AIに囲んでもらう"),
        Shot("enclose"),
        Tap("「AIに囲んでもらう」を閉じる"),
        Tap("選択解除"),
        Right("レイヤー1"),
        Shot("layer-menu"),
        Tap("左右を反転"),
        Check("絵を反転する", |d| {
            let l = &d.editor.project().layers()[d.selected_index()];
            ready(d) && l.values.get("scale.x") == Some(&Value::Number(-1.))
        }),
        Shot("flip"),
        // 別のソフトで描いた絵と、コマを並べた絵を重ねる。
        Bring("夕景.psd"),
        Check("PSDのレイヤー", |d| {
            d.jobs.is_empty() && layer(d, "月") && layer(d, "山")
        }),
        Shot("psd"),
        Bring("花.png"),
        Check("コマを並べた絵", |d| {
            d.jobs.is_empty() && layer(d, "花")
        }),
        Right("花"),
        Tap("コマに分ける"),
        Shot("sheet"),
        Tap("分ける"),
        Check("コマに分かれる", |d| {
            d.jobs.is_empty()
                && d.editor
                    .project()
                    .layers()
                    .iter()
                    .any(|l| matches!(l.content, Content::Image) && l.values.len() > 6)
        }),
        Shot("cels"),
        Bring("歩く.glb"),
        Check("人物を置く", |d| {
            d.jobs.is_empty() && d.editor.project().items(Kind::Object).count() == 1
        }),
        Shot("glb"),
        Tap("手を振る"),
        Tap("このポーズで止める"),
        Check("ポーズを決める", |d| {
            let p = d.editor.project();
            p.items(Kind::Object)
                .any(|o| matches!(o.values.get("motionHold"), Some(Value::Number(t)) if *t > 0.))
        }),
        Shot("pose"),
        // 透明な背景の連番と、動画を渡す。
        Tap("書き出す"),
        Tap("連番"),
        Tap("透明"),
        Shot("export"),
        Slide("書き出しの終わり", -540.),
        Tap("書き出す"),
        Check("連番を書き出す", |d| {
            d.export.label() == "書き出し完了"
        }),
        Shot("frames"),
        Tap("動画"),
        Shot("movie"),
        Tap("書き出す"),
        Check("動画を書き出す", |d| {
            d.export.label() == "書き出し完了" && exported(&d.path, "mp4").is_some()
        }),
        Check("できた動画を見せる", |d| d.export.film_ready()),
        Shot("film"),
        Tap("「書き出し」を閉じる"),
        // 書き出した動画を資料にして、動きを測る。
        Press(Key::Num2),
        Bring("mp4"),
        Check("動画の資料", |d| d.state.references.picture_ready()),
        Tap("動きを測る"),
        Check("動きを測り終える", |d| {
            d.state.references.has_changes()
        }),
        Shot("pace"),
        // 今の作品と並べ、二つの動きの速さを重ねて見る。
        Tap("表示を変える"),
        Tap("左右に並べる"),
        Tap("両方の動きを測る"),
        Check("二つの動きを測り終える", |d| {
            d.state.references.has_both_changes()
        }),
        Shot("pace-pair"),
        Tap("表示を変える"),
        Tap("資料だけ"),
        // 絵の画面へ曲を落とし、一か所を繰り返し聴きながら言葉を残して描く。
        Press(Key::Num2),
        Bring("波.wav"),
        Check("曲の波形", |d| d.jobs.is_empty()),
        Shot("song"),
        Slide("曲の波形", 200.),
        Shot("song-range"),
        Tap("浮かんだ画"),
        Text("波が光る"),
        Tap("残す"),
        Check("浮かんだ画を残す", |d| {
            d.editor
                .project()
                .items(Kind::Note)
                .any(|n| matches!(n.values.get("memo"), Some(Value::Text(t)) if t == "波が光る"))
        }),
        Shot("song-note"),
        Close,
    ]);
}
