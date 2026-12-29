use super::*;
use image::RgbaImage;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use theo_analysis as a;
#[path = "inspect.rs"]
mod inspect;
#[path = "samples.rs"]
mod samples;
#[path = "trial.rs"]
mod trial;

type Answer = Result<Output, &'static str>;
struct Job {
    stop: Arc<AtomicBool>,
    media_cancel: theo_media::Cancel,
    handle: thread::JoinHandle<Answer>,
    started: std::time::Instant,
}
impl Drop for Study {
    fn drop(&mut self) {
        self.cancel()
    }
}
#[derive(Default)]
pub(super) struct Study {
    pub(super) palette_height: f32,
    tracing: Option<thread::JoinHandle<Vec<KeyId>>>,
    mode: usize,
    next_mode: Option<usize>,
    tab: usize,
    part: bool,
    stamp: Option<(f64, u64)>,
    job: Option<Job>,
    output: Option<Output>,
    msg: String,
    trace_ids: Vec<KeyId>,
    points: Vec<[f64; 2]>,
    free: bool,
    interval: [Option<f64>; 2],
    work_time: Option<f64>,
}
struct Output {
    left: Side,
    right: Option<Side>,
    problem: Option<&'static str>,
}
#[derive(Default)]
struct Side {
    picture: Option<TextureHandle>,
    data: Option<a::Analysis>,
    motion: Option<a::Motion>,
    changes: Vec<([f64; 2], f64)>,
    mask: Option<TextureHandle>,
    color: usize,
    pressing: bool,
    guides: [bool; 3],
    size: [f32; 2],
    error: Option<&'static str>,
}
impl Study {
    pub(super) fn measurement(
        &self,
        p: &Project,
        i: &Item,
        note: KeyId,
        draft: &Draft,
    ) -> Option<Op> {
        let side = &self.output.as_ref()?.left;
        let (method, value, unit) = if let Some(v) = &side.data {
            match self.tab {
                0 => {
                    let c = v.palette.get(side.color)?;
                    let [r, g, b] = c.rgb.map(inspect::srgb);
                    (
                        format!("#{r:02X}{g:02X}{b:02X} の面積"),
                        100. * c.fraction as f64,
                        "%",
                    )
                }
                1 => ("平均の明るさ".into(), 100. * v.mean as f64, "%"),
                2 => ("余白".into(), 100. * v.space.ok()? as f64, "%"),
                _ => (
                    "輪郭の幅の中央値".into(),
                    v.texture.widths.ok()?[1] as f64,
                    "px",
                ),
            }
        } else if !side.changes.is_empty() {
            (
                "コマ間の変化が最も大きい時の面積".into(),
                side.changes.iter().map(|x| x.1).reduce(f64::max)?,
                "%",
            )
        } else {
            let m = side.motion.as_ref()?;
            (
                "最高の速さ".into(),
                m.curve.iter().map(|s| s.px_per_second).reduce(f64::max)?,
                "px/秒",
            )
        };
        let mut item = Item::new(p.next_id(K::Measurement), None)
            .with("reference", V::Ref(Some(i.id)))
            .with("note", V::Ref(Some(note)))
            .with("version", V::Text(text(i, "version").into()))
            .with("method", V::Text(method))
            .with("unit", V::Text(unit.into()))
            .with("result", V::Number(value));
        if self.part {
            if self.points != draft.points {
                return None;
            }
            item = item.with("region", V::Points(self.points.clone())).with(
                "shape",
                V::Choice(if self.free { "freehand" } else { "rectangle" }.into()),
            );
        }
        if !side.changes.is_empty() {
            item = item
                .with("start", V::Time(side.changes.first()?.0[0].into()))
                .with("end", V::Time(side.changes.last()?.0[1].into()));
        } else if let Some(m) = &side.motion {
            item = item
                .with("start", V::Time(m.curve.first()?.times[0].into()))
                .with("end", V::Time(m.curve.last()?.times[1].into()));
        } else if let Some((t, _)) = self.stamp {
            item = item
                .with("start", V::Time(t.into()))
                .with("end", V::Time(t.into()));
        }
        Some(Op::Create(item))
    }
    pub(super) fn note_changed(&mut self, revision: u64) {
        if let Some(stamp) = &mut self.stamp {
            stamp.1 = revision;
        }
    }
    pub(super) fn enclosed(&mut self) {
        self.clear();
        self.part = true;
        self.next_mode = Some(5);
        self.tab = 0;
    }
    pub(super) fn bars(&self) -> &[([f64; 2], f64)] {
        self.output
            .as_ref()
            .map_or(&[], |out| out.left.changes.as_slice())
    }
    pub(super) fn cancel(&mut self) {
        if let Some(j) = self.job.take() {
            self.mode = 0;
            j.media_cancel.cancel();
            j.stop.store(true, Relaxed)
        }
    }
    fn clear(&mut self) {
        self.cancel();
        self.tracing = None;
        self.work_time = None;
        self.output = None;
        self.msg.clear();
        self.trace_ids.clear();
        self.mode = 0;
    }
    pub(super) fn mirrored(&self) -> bool {
        self.mode == 7 && self.texture().is_some()
    }
    pub(super) fn showing_results(&self) -> bool {
        self.mode == 5 && self.output.is_some()
    }
    pub(super) fn texture(&self) -> Option<TextureId> {
        Some(self.output.as_ref()?.left.picture.as_ref()?.id())
    }
    pub(super) fn work_texture(&self) -> Option<TextureId> {
        Some(self.output.as_ref()?.right.as_ref()?.picture.as_ref()?.id())
    }
    pub(super) fn overlay(&self, p: &Painter, r: Rect) {
        if let Some(o) = &self.output {
            o.left.paint(p, r, self.tab)
        }
    }
    pub(super) fn work_overlay(&self, p: &Painter, r: Rect) {
        if let Some(o) = self.output.as_ref().and_then(|o| o.right.as_ref()) {
            o.paint(p, r, self.tab)
        }
    }
    fn poll(&mut self, ui: &mut Ui) {
        if self.job.as_ref().is_some_and(|j| j.handle.is_finished()) {
            let job = self.job.take().unwrap();
            match job.handle.join().unwrap_or(Err(
                "測定が中断しました。囲みは残っています。範囲を小さくして測り直してください。",
            )) {
                Ok(o) => {
                    self.output = Some(o);
                }
                Err(e) => {
                    self.msg = e.into();
                    self.mode = 0;
                }
            }
        }
        if let Some(started) = self.job.as_ref().map(|j| j.started) {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(format!(
                    "絵を調べています　{:.1} 秒",
                    started.elapsed().as_secs_f32()
                ));
                if ui.button("取りやめる").clicked() {
                    self.clear()
                }
            });
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }
}
fn modes() -> [(usize, &'static str); 7] {
    [
        (0, "元の絵"),
        (1, "白黒"),
        (2, "大きな形"),
        (3, "色だけ"),
        (4, "動きだけ"),
        (6, "三段階"),
        (7, "左右反転"),
    ]
}
const VIEWS: [&str; 3] = ["資料だけ", "左右に並べる", "作品に重ねる"];
pub(super) fn search_choices(s: &State, out: &mut commands::Choices) {
    for (i, name) in VIEWS.into_iter().enumerate() {
        out.selected(name, "資料 見方を変える", move |d| {
            d.state.references.compare = i
        });
    }
    for (mode, label) in modes() {
        if mode == 4 && !s.frame.as_ref().is_some_and(|f| f.duration > 0.) {
            continue;
        }
        out.selected(
            &format!("資料　{label}"),
            "見方を変える",
            move |d| d.state.references.study.next_mode = Some(mode),
        );
    }
    if s.draft.points.len() >= 2 {
        for (part, label) in [(false, "全体"), (true, "囲んだ所")] {
            out.selected(&format!("測る範囲　{label}"), "資料", move |d| {
                let study = &mut d.state.references.study;
                if study.part != part {
                    study.part = part;
                    study.clear();
                }
            });
        }
    }
    if s.study.job.is_some() {
        return;
    }
    if !s.study.showing_results() {
        out.selected("資料を測る", "分析 測定", |d| {
            let study = &mut d.state.references.study;
            study.next_mode = Some(5);
            study.tab = 0;
        });
    } else {
        out.selected("測定を閉じる", "資料", |d| {
            d.state.references.study.clear()
        });
    }
    if s.frame.as_ref().is_some_and(|f| f.duration > 0.) {
        out.selected("動きを測る", "資料", |d| {
            let study = &mut d.state.references.study;
            study.next_mode = Some(5);
            study.tab = 4;
        });
    }
}
pub(super) fn actions(s: &mut State, ui: &mut Ui) {
    let Some(f) = &s.frame else { return };
    if s.draft.points.len() < 2 {
        if s.study.part {
            s.study.clear();
            s.study.part = false;
        }
    } else {
        ui.menu_button(
            if s.study.part {
                "囲んだ所"
            } else {
                "全体"
            },
            |ui| {
                for (value, label) in [(false, "全体"), (true, "囲んだ所")] {
                    if ui
                        .selectable_value(&mut s.study.part, value, label)
                        .changed()
                    {
                        s.study.clear();
                        ui.close();
                    }
                }
            },
        );
    }
    if !s.study.showing_results() {
        if ui
            .button(if s.compare == 1 {
                "資料を測る"
            } else {
                "測る"
            })
            .on_hover_text("配色や光、構図を調べて、今の作品で試す")
            .clicked()
        {
            s.study.next_mode = Some(5);
            s.study.tab = 0;
        }
    } else if ui.button("測定を閉じる").clicked() {
        s.study.clear();
    }
    if f.duration > 0. && ui.button("動きを測る").clicked() {
        s.study.next_mode = Some(5);
        s.study.tab = 4;
    }
    ui.menu_button("見方を変える", |ui| {
        for (j, label) in VIEWS.iter().enumerate() {
            if ui.selectable_value(&mut s.compare, j, *label).clicked() {
                ui.close();
            }
        }
        ui.separator();
        for (mode, label) in modes() {
            if mode == 4 && f.duration == 0. {
                continue;
            }
            if ui.selectable_label(s.study.mode == mode, label).clicked() {
                s.study.next_mode = Some(mode);
                ui.close();
            }
        }
    });
}
pub(super) fn controls(d: &mut Doc, s: &mut State, i: &Item, ui: &mut Ui) {
    let Some(f) = &s.frame else { return };
    let study = &mut s.study;
    let stamp = (f.time, d.revision);
    let moving = study.tab == 4 && study.mode == 5;
    if study
        .stamp
        .is_some_and(|(t, v)| v != stamp.1 || (!moving && t != f.time))
        || study.part && (study.points != s.draft.points || study.free != s.free)
        || study
            .work_time
            .is_some_and(|t| t != d.editor.project().workspace.time)
        || moving && study.interval != [s.draft.start, s.draft.end]
    {
        study.clear();
        study.stamp = None;
        study.points.clone_from(&s.draft.points);
        study.free = s.free
    }
    study.poll(ui);
    if s.compare != 1 {
        study.trace_ids.clear();
        study.tracing = None;
    }
    let mut start = study.next_mode.take();
    let mut pair = false;
    if s.compare == 1 {
        ui.horizontal_wrapped(|ui| {
            ui.label("作品の時刻");
            let mut t = d.editor.project().workspace.time;
            if ui
                .add(
                    DragValue::new(&mut t)
                        .speed(0.01)
                        .range(0.0..=86400.)
                        .suffix(" 秒"),
                )
                .changed()
            {
                d.editor.workspace().time = t;
                d.refresh = true;
                study.clear()
            }
            if ui.button("両方を測る").clicked() {
                start = Some(5);
                pair = true;
                if study.tab == 4 {
                    study.tab = 0
                }
            }
            if f.duration > 0. && ui.button("両方の動きを測る").clicked() {
                start = Some(5);
                pair = true;
                study.tab = 4;
            }
            ui.label("右の絵をクリックして作り方をたどる");
        });
    }
    if let Some(mode) = start {
        study.clear();
        if mode != 0 {
            s.play = false;
            study.mode = mode;
            study.stamp = Some(stamp);
            study.points.clone_from(&s.draft.points);
            study.free = s.free;
            let stop = Arc::new(AtomicBool::new(false));
            let flag = stop.clone();
            study.work_time = pair.then_some(d.editor.project().workspace.time);
            study.interval = [s.draft.start, s.draft.end];
            let input = samples::Input::new(d, i, f, &s.draft, study, pair);
            let ctx = ui.ctx().clone();
            let media_cancel = theo_media::Cancel::default();
            let token = media_cancel.clone();
            let handle = thread::spawn(move || input.run(&ctx, &|| flag.load(Relaxed), token));
            study.job = Some(Job {
                media_cancel,
                stop,
                handle,
                started: std::time::Instant::now(),
            });
        }
    }
    if study.mirrored() {
        ui.weak("左右反転中です。色を拾うときや囲むときは元の絵に戻してください。");
    }
    if study.mode == 4 {
        ui.weak("明るい所は次のコマとの差です。カメラの動きも含みます。");
    }
    if !study.msg.is_empty() {
        ui.label(&study.msg);
    }
}
pub(super) fn results(d: &mut Doc, s: &mut State, ui: &mut Ui) {
    let study = &mut s.study;
    let top = ui.cursor().top();
    let mut bottom = top;
    study.palette_height = 0.;
    study.links(d, ui);
    let Some(out) = &mut study.output else { return };
    if let Some(e) = out.problem {
        ui.label(e);
    }
    if study.mode != 5 {
        return;
    }
    if study.tab != 4 {
        ui.horizontal_wrapped(|ui| {
            if s.writing {
                ui.visuals_mut().selection.bg_fill = Color32::from_gray(88);
            }
            for (j, l) in ["配色を見る", "光を見る", "構図を見る", "質感を見る"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut study.tab, j, *l);
            }
            if study.tab != 3 && (study.tab == 0 || out.right.is_some()) {
                trial::choices(d, ui, out, study.tab, &mut study.msg);
            }
            if study.tab == 2 {
                for (j, label) in ["三分割", "対角線", "差の大きい所"].iter().enumerate()
                {
                    if ui.toggle_value(&mut out.left.guides[j], *label).changed()
                        && let Some(right) = &mut out.right
                    {
                        right.guides = out.left.guides;
                    }
                }
            }
        });
    }
    let tab = study.tab;
    let scale = out
        .left
        .changes
        .iter()
        .chain(
            out.right
                .iter()
                .filter(|_| s.compare == 1)
                .flat_map(|side| &side.changes),
        )
        .map(|entry| entry.1)
        .fold(0.1, f64::max);
    let (jump, time) = if s.compare == 1
        && let Some(right) = &mut out.right
    {
        ui.columns(2, |cols| {
            (
                out.left
                    .details(&mut cols[0], tab, "資料", scale, &mut bottom),
                right.details(&mut cols[1], tab, "作品", scale, &mut bottom),
            )
        })
    } else {
        (out.left.details(ui, tab, "資料", scale, &mut bottom), None)
    };
    if bottom > top {
        study.palette_height = (bottom - top + ui.spacing().item_spacing.y).ceil();
    }
    if let Some(t) = jump {
        s.play = false;
        s.at = t
    }
    if let Some(t) = time {
        d.editor.workspace().time = t;
        d.refresh = true;
        study.work_time = Some(t);
        study.tracing = None;
        study.trace_ids.clear();
        if let Some(r) = &mut out.right {
            r.picture = None
        }
    }
    if (tab == 4 && out.left.changes.is_empty()) || (matches!(tab, 1 | 2) && out.right.is_none()) {
        trial::choices(d, ui, out, tab, &mut study.msg);
    }
}
#[cfg(test)]
impl State {
    pub(in crate::ui) fn study_color(&self) -> String {
        let c = &self
            .study
            .output
            .as_ref()
            .unwrap()
            .left
            .data
            .as_ref()
            .unwrap()
            .palette[0];
        let [r, g, b] = c.rgb.map(inspect::srgb);
        format!("#{r:02X}{g:02X}{b:02X}")
    }
    pub(in crate::ui) fn has_changes(&self) -> bool {
        self.study
            .output
            .as_ref()
            .is_some_and(|o| !o.left.changes.is_empty())
    }
    pub(in crate::ui) fn traced(&self) -> bool {
        !self.study.trace_ids.is_empty()
    }
    pub(in crate::ui) fn filtered(&self) -> bool {
        self.study.texture().is_some()
    }
    pub(in crate::ui) fn paired(&self) -> bool {
        self.study
            .output
            .as_ref()
            .is_some_and(|o| o.right.is_some())
    }
    pub(in crate::ui) fn measured(&self) -> bool {
        self.study
            .output
            .as_ref()
            .is_some_and(|o| o.left.data.is_some())
    }
}
