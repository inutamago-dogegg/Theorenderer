use super::*;
use theo_core::eval::dynamics::*;

pub(super) struct Job {
    stamp: u64,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    task: Option<std::thread::JoinHandle<theo_core::Checked<Vec<Op>>>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed)
    }
}
pub(super) fn bar(
    ui: &mut Ui,
    s: &mut State,
    ch: &mut Changes<'_>,
    stamp: u64,
    playing: &mut bool,
) -> Option<f64> {
    if let Some(mut job) = s.baking.take() {
        if job.stamp != stamp {
            s.message="作品が変わったため固定を中止しました。変更は残っています。もう一度固定してください。".into();
        } else if job
            .task
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            match job.task.take().unwrap().join() {
                Ok(Ok(ops)) => ch.ops.extend(ops),
                _ => {
                    s.message =
                        "固定できません。前の動きは残っています。入力と長さを確認してください。"
                            .into()
                }
            }
        } else {
            ui.horizontal(|ui| {
                ui.label("動きを固定しています");
                if !action(ui, "中止") {
                    s.baking = Some(job)
                }
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        return None;
    }
    let selected = s
        .selected
        .first()
        .and_then(|id| ch.p.item(*id).ok())
        .filter(|i| s.selected.len() == 1 && matches!(spec(i).0, "spring" | "flow"));
    let Some(i) = selected else {
        if !ch.p.items(K::Node).any(|i|i.stage==Some(ch.stage) && purpose::of_node(i)==s.purpose && matches!(i.values.get("op"),Some(V::Choice(op)) if matches!(op.as_str(),"spring"|"flow"|"time"|"cycle"|"noise"|"wave"))){return None}
        let mut t = ch.p.workspace.time;
        let mut seek = None;
        ui.horizontal_wrapped(|ui| {
            if action(ui, if *playing { "停止" } else { "再生" }) {
                *playing = !*playing
            }
            if action(ui, "先頭へ") {
                seek = Some(0.)
            }
            if ui
                .add(
                    DragValue::new(&mut t)
                        .speed(0.01)
                        .range(0.0..=86400.)
                        .suffix(" 秒"),
                )
                .changed()
            {
                seek = Some(t)
            }
        });
        return seek;
    };
    let id = i.id;
    let past = saved(i, "bake");
    let mut at = tick(ch.p.workspace.time);
    let key = ui.make_persistent_id(("end", &ch.p.project_id, id));
    let mut end = ui
        .data(|d| d.get_temp::<usize>(key))
        .unwrap_or_else(|| {
            let last = past.len().max(saved(i, "previousBake").len());
            if last > 1 { last - 1 } else { 180 }
        })
        .max(past.len().saturating_sub(1));
    let mut seek = None;
    ui.horizontal_wrapped(|ui| {
        if action(ui, if *playing { "停止" } else { "再生" }) {
            *playing = !*playing
        }
        if action(ui, "中ほどへ") {
            seek = Some((end / 2) as f64 / HZ)
        }
        if action(ui, "先頭へ") {
            seek = Some(0.)
        }
        if ui
            .add(
                DragValue::new(&mut at)
                    .range(0..=LIMIT)
                    .prefix("今 ")
                    .suffix(" コマ"),
            )
            .changed()
        {
            seek = Some(at as f64 / HZ)
        }
        if at >= past.len()
            && ch.p.keys(&id.at("input")).is_empty()
            && !edges(ch.p).any(|(_, _, a)| *a == id.at("input"))
            && let Ok(V::Number(x)) = ch.p.read_value(&id.at("input"))
            && let Ok(V::Number(origin)) = ch.p.read_value(&id.at("offset"))
            && action(ui, "向きを反転")
        {
            let next = if spec(i).0 == "spring" {
                2. * origin - x
            } else {
                -x
            };
            ch.ops.push(Op::Set(id.at("input"), V::Number(next)));
        }
        if !past.is_empty() {
            ui.label(format!("{} コマまで固定", past.len() - 1));
            if at < past.len()
                && action(ui, "ここから直す")
                && let Ok(ops) = revise(i, at)
            {
                *playing = false;
                ch.ops.extend(ops)
            }
        }
        ui.add(
            DragValue::new(&mut end)
                .range(past.len().saturating_sub(1).clamp(1, LIMIT)..=LIMIT)
                .prefix("終わり ")
                .suffix(" コマ"),
        );
        ui.data_mut(|d| d.insert_temp(key, end));
        if end >= past.len() && action(ui, "動きを固定") {
            let p = ch.p.clone();
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = cancel.clone();
            match std::thread::Builder::new().spawn(move || freeze_until(&p, id, end, Some(flag))) {
                Ok(task) => {
                    s.baking = Some(Job {
                        stamp,
                        task: Some(task),
                        cancel,
                    });
                    ui.ctx().request_repaint()
                }
                Err(_) => {
                    s.message =
                        "固定を始められません。動きは残っています。もう一度お試しください。".into()
                }
            }
        }
        if action(ui, "終わりへ") {
            seek = Some(end as f64 / HZ)
        }
        if i.values.contains_key("previousBake") && action(ui, "前の動きと入れ替える") {
            ch.ops.extend(swap(i))
        }
    });
    seek
}
