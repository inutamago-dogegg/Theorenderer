use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use theo_core::{
    Checked, Id as Target,
    eval::dynamics::{
        HZ, LIMIT,
        range::{self, Range},
        tick as frame,
    },
};

#[derive(Default)]
pub(super) struct State {
    job: Option<Job>,
    cached_revision: u64,
    statuses: std::collections::BTreeMap<Target, Option<range::Status>>,
    trial: Option<Trial>,
}
struct Job {
    id: Target,
    span: Range,
    cancel: Arc<AtomicBool>,
    done: Arc<AtomicUsize>,
    result: std::sync::mpsc::Receiver<Checked<Vec<Op>>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
struct Trial {
    id: Target,
    revision: u64,
    error: f64,
    minimum: f64,
    ops: Vec<Op>,
    project: Project,
}
impl State {
    pub(super) fn computing(&self) -> bool {
        self.job.is_some()
    }
    pub(super) fn editing(&self) -> bool {
        self.trial.is_some()
    }
}

pub(in crate::ui) fn targets(p: &Project) -> Vec<(Target, String)> {
    p.items(Kind::Node)
        .filter(|i| i.stage == Some(p.selected_stage()))
        .filter_map(|i| {
            let Value::Choice(op) = i.values.get("op")? else {
                return None;
            };
            let kind = match op.as_str() {
                "spring" => "揺れ",
                "flow" => "流れ",
                _ => return None,
            };
            let label = match i.values.get("name") {
                Some(Value::Text(s)) if !s.is_empty() => format!("{s}　{kind}"),
                _ => format!("{kind} {}", i.id.1),
            };
            Some((i.id, label))
        })
        .collect()
}

pub(in crate::ui) fn start(d: &mut Doc, id: Target) {
    let p = d.editor.project();
    let [a, b] = d
        .state
        .motion
        .range
        .filter(|[_, b]| *b <= duration(p))
        .unwrap_or([0., duration(p)]);
    let span = Range {
        start: frame(a),
        end: ((b * HZ - 1e-9).ceil() as usize)
            .saturating_sub(1)
            .max(frame(a)),
        step: 1,
    };
    let m = &mut d.state.motion;
    m.open = true;
    m.graph = 0;
    m.reveal = Some(id.at("out"));
    run(d, Action::Freeze(id, span));
}

pub(super) fn sync_time(d: &mut Doc) {
    if let Some(t) = &mut d.state.motion.fixed.trial {
        t.project.workspace.time = d.editor.project().workspace.time;
    }
}
pub(super) fn poll(d: &mut Doc, ui: &Ui) {
    if d.state.motion.fixed.editing() && preview(d).is_none() {
        d.state.motion.fixed.trial = None;
        d.refresh = true;
    }
    let Some(job) = d.state.motion.fixed.job.as_ref() else {
        return;
    };
    if d.previewing() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(40));
        return;
    }
    let result = match job.result.try_recv() {
        Ok(result) => result,
        Err(std::sync::mpsc::TryRecvError::Empty) => {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(40));
            return;
        }
        Err(_) => Err("もう一度固定してください。"),
    };
    let id = job.id;
    d.state.motion.fixed.job = None;
    if let Ok(item) = d.editor.project().item(id)
        && let Some(Value::Choice(op)) = item.values.get("op")
        && matches!(op.as_str(), "spring" | "flow")
    {
        if let Ok(ops) = &result {
            match range::matches_source(d.editor.project(), id, ops) {
                Ok(true) => {}
                Ok(false) => return,
                Err(e) => {
                    d.error = e.into();
                    return;
                }
            }
        }
        apply(d, result)
    }
}
fn apply(d: &mut Doc, result: Checked<Vec<Op>>) {
    match result {
        Ok(ops) => d.apply_ops(ops),
        Err(e) => d.error = e.into(),
    }
}

pub(super) fn preview(d: &Doc) -> Option<&Project> {
    let t = d.state.motion.fixed.trial.as_ref()?;
    let p = d.editor.project();
    (d.state.motion.open
        && p.revision == t.revision
        && p.selected_stage() == t.project.selected_stage())
    .then_some(&t.project)
}

fn trial(p: &Project, id: Target, mut error: f64, mut minimum: f64) -> Checked<Trial> {
    let ops = match range::to_keys(p, id, error, None) {
        Ok(ops) => ops,
        Err(e) if error == 0. && p.keys(&id.at("fixedValue")).is_empty() => {
            let data = theo_core::eval::dynamics::saved(p.item(id)?, "fixedRange");
            let mut high = data.iter().skip(2).map(|v| v[1].abs()).fold(0., f64::max) * 2.;
            if !high.is_finite() || high == 0. {
                return Err(e);
            }
            let mut best = range::to_keys(p, id, high, None)?;
            let mut low = 0.;
            for _ in 0..24 {
                let mid = (low + high) * 0.5;
                if let Ok(ops) = range::to_keys(p, id, mid, None) {
                    high = mid;
                    best = ops
                } else {
                    low = mid
                }
            }
            minimum = high;
            error = high;
            best
        }
        Err(e) => return Err(e),
    };
    let mut editor = theo_core::Editor::new(p.clone());
    editor.manual(ops.clone())?;
    Ok(Trial {
        id,
        revision: p.revision,
        error,
        minimum,
        ops,
        project: editor.project().clone(),
    })
}

pub(super) fn tools(d: &mut Doc, ui: &mut Ui) {
    let Some(mut t) = d.state.motion.fixed.trial.take() else {
        return;
    };
    let mut accept = false;
    let mut cancel = false;
    ui.horizontal(|ui| {
        ui.label("許す差");
        let mut error = t.error;
        if ui
            .add(
                DragValue::new(&mut error)
                    .speed(0.001)
                    .max_decimals(10)
                    .range(t.minimum..=f64::MAX),
            )
            .changed()
        {
            match trial(d.editor.project(), t.id, error, t.minimum) {
                Ok(next) => {
                    t = next;
                    d.refresh = true
                }
                Err(e) => d.error = e.into(),
            }
        }
        ui.label(format!(
            "キー {} 個",
            t.project.keys(&t.id.at("fixedValue")).len()
        ));
        cancel = ui.button("やめる").clicked();
        accept = primary(ui, "キーにする").clicked();
    });
    if accept {
        d.state.motion.reveal = Some(t.id.at("fixedValue"));
        d.apply_ops(t.ops);
    } else if cancel {
        d.refresh = true
    } else {
        d.state.motion.fixed.trial = Some(t)
    }
}

pub(super) enum Action {
    Freeze(Target, Range),
    Start(Target),
    Stop,
    Release(Target),
    Keys(Target),
    Switch(Target, bool),
}
pub(super) fn run(d: &mut Doc, action: Action) {
    let p = d.editor.project();
    match action {
        Action::Start(id) => start(d, id),
        Action::Stop => d.state.motion.fixed.job = None,
        Action::Freeze(id, span) => {
            if span.end > LIMIT {
                d.error = "固定する範囲を600秒以内にしてください。".into();
                return;
            }
            let state = &mut d.state.motion.fixed;
            if state.job.is_some() || state.editing() {
                return;
            }
            let p = p.clone();
            let cancel = Arc::new(AtomicBool::new(false));
            let done = Arc::new(AtomicUsize::new(0));
            let flag = cancel.clone();
            let count = done.clone();
            let (send, result) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .spawn(move || {
                    let _ = send.send(range::freeze_with_progress(&p, id, span, Some(flag), count));
                })
                .is_ok()
            {
                state.job = Some(Job {
                    id,
                    span,
                    cancel,
                    done,
                    result,
                });
            } else {
                d.error = "動きの固定を始められません。".into()
            }
        }
        Action::Release(id) => {
            let result = p.item(id).and_then(range::release);
            apply(d, result)
        }
        Action::Switch(id, on) => {
            let result = range::use_keys(p, id, on);
            apply(d, result)
        }
        Action::Keys(id) => match trial(p, id, 0., 0.) {
            Ok(t) => {
                d.state.motion.fixed.trial = Some(t);
                d.refresh = true
            }
            Err(e) => d.error = e.into(),
        },
    }
}

#[test]
fn long_motion_opens_with_an_editable_key_count() {
    use theo_core::{Editor, FIRST, Item};
    let id = Target(Kind::Node, 1);
    let mut editor = Editor::new(Project::new("流れ".into(), 64, 64).unwrap());
    let mut data = vec![[0., 2100.], [1., 0.]];
    data.extend((0..=2100).map(|i| [i as f64, (i as f64 * 0.17).sin()]));
    editor
        .manual(vec![Op::Create(
            Item::new(id, Some(FIRST))
                .with("op", Value::Choice("flow".into()))
                .with("fixedSource", Value::Text("0".repeat(64)))
                .with("fixedRange", Value::Points(data)),
        )])
        .unwrap();
    let t = trial(editor.project(), id, 0., 0.).unwrap();
    assert!(t.error > 0.);
    assert!((2..=2048).contains(&t.project.keys(&id.at("fixedValue")).len()));
    assert!(editor.project().keys(&id.at("fixedValue")).is_empty());
}

pub(super) struct Band<'a> {
    pub p: &'a Project,
    pub revision: u64,
    pub label: &'a str,
    pub id: Target,
    pub rect: Rect,
    pub origin: f32,
    pub px: f32,
}

impl Band<'_> {
    pub(super) fn show(self, ui: &mut Ui, state: &mut State) -> Option<Action> {
        let Self {
            p,
            revision,
            label,
            id,
            rect,
            origin,
            px,
        } = self;
        if state.cached_revision != revision {
            state.statuses.clear();
            state.cached_revision = revision;
        }
        let busy = state.job.is_some() || state.editing();
        let status = state
            .statuses
            .entry(id)
            .or_insert_with(|| range::status(p, id).ok().flatten());
        let job = state.job.as_ref().filter(|j| j.id == id);
        let g = ui.painter_at(rect);
        let mut action = None;
        let hit = ui.interact(
            rect,
            ui.scope_id().with(("motion-band", id)),
            Sense::click(),
        );
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        let x = |t: usize| origin + t as f32 / HZ as f32 * px;
        let span = job
            .map(|j| j.span)
            .or_else(|| status.as_ref().map(|s| s.range));
        let stale = status.as_ref().is_some_and(|s| s.stale);
        g.rect_filled(rect, 0, PANEL);
        if let Some(mut r) = span {
            if !busy {
                for (left, t) in [(true, r.start), (false, r.end)] {
                    let edge = Rect::from_center_size(
                        pos2(x(t), rect.center().y),
                        vec2(10., rect.height()),
                    )
                    .intersect(rect);
                    if !edge.is_positive() {
                        continue;
                    }
                    let handle = ui
                        .interact(edge, hit.id.with(left), Sense::drag())
                        .on_hover_cursor(CursorIcon::ResizeHorizontal);
                    if (handle.dragged() || handle.drag_stopped())
                        && let Some(q) = ui.input(|i| i.pointer.interact_pos())
                    {
                        let t =
                            frame(markers::snap(p, f64::from((q.x - origin) / px), px)).min(LIMIT);
                        if left {
                            r.start = t.min(r.end)
                        } else {
                            r.end = t.max(r.start)
                        }
                        if handle.drag_stopped() && Some(r) != span {
                            action = Some(Action::Freeze(id, r))
                        }
                    }
                }
            }

            let a = x(r.start);
            let b = x(r.end).max(a + 2.);
            let mut fill = rect;
            fill.min.x = a;
            fill.max.x = job.map_or(b, |j| {
                let fraction = j.done.load(Ordering::Relaxed) as f32 / (r.end + 1) as f32;
                a + (b - a) * fraction
            });
            g.rect_filled(fill, 0, DARK.linear_multiply(0.56));
            if stale && job.is_none() && fill.intersects(rect) {
                let clip = fill.intersect(rect);
                let stripes = g.with_clip_rect(clip);
                let mut at = clip.left() - rect.height();
                while at < clip.right() {
                    stripes.line_segment(
                        [
                            pos2(at, rect.bottom()),
                            pos2(at + rect.height(), rect.top()),
                        ],
                        Stroke::new(3., PAPER),
                    );
                    at += 8.;
                }
                if hit.clicked()
                    && !busy
                    && hit.interact_pointer_pos().is_some_and(|q| clip.contains(q))
                {
                    action = Some(Action::Freeze(id, r))
                }
            }
            for edge in [a, b] {
                g.vline(edge, rect.y_range(), Stroke::new(3., DARK));
            }
        }
        if let Some(t) = state.trial.as_ref().filter(|t| t.id == id) {
            for key in t.project.keys(&id.at("fixedValue")) {
                let at = origin + key.time.seconds() as f32 * px;
                g.vline(at, rect.y_range(), Stroke::new(1., WHITE));
            }
        }
        g.vline(
            origin + p.workspace.time as f32 * px,
            rect.y_range(),
            Stroke::new(1.5, DARK),
        );
        hit.context_menu(|ui| {
            if job.is_some() {
                if ui.button("中止").clicked() {
                    action = Some(Action::Stop)
                }
            } else if !busy {
                if ui.button("固定").clicked() {
                    action = Some(Action::Start(id))
                }
                if let Some(s) = status.as_ref() {
                    if ui.button("固定を外す").clicked() {
                        action = Some(Action::Release(id))
                    }
                    if p.keys(&id.at("fixedValue")).is_empty() {
                        if ui.button("キーにする").clicked() {
                            action = Some(Action::Keys(id))
                        }
                    } else if ui
                        .button(if s.keys {
                            "固定した動きに戻す"
                        } else {
                            "キーを使う"
                        })
                        .clicked()
                    {
                        action = Some(Action::Switch(id, !s.keys))
                    }
                }
            }
            if action.is_some() {
                ui.close()
            }
        });
        action
    }
}
