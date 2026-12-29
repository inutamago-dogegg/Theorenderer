use super::*;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Instant;
use theo_core::Op;

#[derive(Clone)]
pub struct Progress {
    status: Arc<Mutex<(String, Option<f32>)>>,
    stop: Arc<AtomicBool>,
}
#[cfg_attr(not(test), allow(dead_code))]
impl Progress {
    pub fn report(&self, what: impl Into<String>, fraction: Option<f32>) {
        *self.status.lock().unwrap() = (
            what.into(),
            fraction.filter(|v| v.is_finite()).map(|v| v.clamp(0., 1.)),
        );
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}
type ImportAction = Box<dyn FnOnce(&mut Doc, incoming::Input, Pos2) + Send>;
type SequenceAction = Box<dyn FnOnce(&mut Doc, Vec<Op>) + Send>;
pub(super) enum Import {
    Svg(theo_core::Id, mpsc::Receiver<theo_media::svg::Picture>),
    Photo(theo_core::Id, mpsc::Receiver<Option<(u32, u32)>>),
    Sequence(SequenceAction),
    Model,
    Psd {
        anchor: theo_core::Id,
        stage: theo_core::Id,
        group: Option<u64>,
        ready: mpsc::Receiver<theo_core::psd::Prepared>,
    },
    Motion(theo_core::Id, f64, bool),
    Place(ImportAction, Pos2),
    Assign(Vec<theo_core::Addr>),
    Environment(theo_core::Id),
}
pub struct Job {
    pending: Option<Box<dyn FnOnce() + Send>>,
    start: Instant,
    project_id: String,
    import: Option<Import>,
    progress: Progress,
    result: mpsc::Receiver<Result<Vec<Op>, String>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.progress.stop.store(true, Ordering::Relaxed)
    }
}
impl Doc {
    // 最初の写真が空の層を引き継いだときだけ、同じ層に届く残りの写真も追従する。
    pub(super) fn replace_photo_anchor(&mut self, old: theo_core::Id, new: theo_core::Id) {
        for job in &mut self.jobs {
            if let Some(Import::Photo(anchor, _) | Import::Svg(anchor, _)) = &mut job.import
                && *anchor == old
            {
                *anchor = new;
            }
        }
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn start_job(
        &mut self,
        name: &str,
        work: impl FnOnce(Progress) -> Result<Vec<Op>, String> + Send + 'static,
    ) {
        self.enqueue(name, None, work)
    }
    pub(super) fn import_file(
        &mut self,
        path: PathBuf,
        kind: &'static str,
        run: impl FnOnce(&mut Doc, incoming::Input, Pos2) + Send + 'static,
        pos: Pos2,
    ) {
        self.import_checked(path, kind, Import::Place(Box::new(run), pos), |_| Ok(()))
    }
    pub(super) fn import_psd(&mut self, path: PathBuf, group: Option<u64>) {
        let layer = &self.editor.project().layers()[self.selected_index()];
        let (tx, ready) = mpsc::channel();
        let action = Import::Psd {
            anchor: layer.uid(),
            stage: layer.stage,
            group,
            ready,
        };
        let root = self.path.clone();
        let title = format!("「{}」の取り込み", incoming::file_name(&path));
        self.enqueue(&title.clone(), Some(action), move |progress| {
            let doc =
                theo_core::psd::read(path.clone(), progress.stop.clone()).map_err(str::to_owned)?;
            let prepared = doc
                .prepare(path, &root, render::lettering::encode, |v| {
                    progress.report(&title, Some(v))
                })
                .map_err(|e| e.to_string())?;
            tx.send(prepared).map_err(|_| "中止".to_owned())?;
            Ok(Vec::new())
        });
    }
    pub(super) fn import_checked(
        &mut self,
        path: PathBuf,
        kind: &'static str,
        action: Import,
        validate: impl FnOnce(&storage::AssetFile) -> Result<(), String> + Send + 'static,
    ) {
        use theo_core::{Item, Kind, Value};
        let root = self.path.clone();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let item = Item::new(self.editor.project().next_id(Kind::Asset), None)
            .with("type", Value::Choice(kind.into()))
            .with("source", Value::Text(path.to_string_lossy().into_owned()))
            .with("name", Value::Text(name.clone()));
        let motion = matches!(&action, Import::Motion(..));
        self.enqueue(
            &format!("「{name}」の取り込み"),
            Some(action),
            move |p| {
                let task = storage::import_asset(&root, &path, item).map_err(|e| e.to_string())?;
                while !task.is_finished() {
                    if p.cancelled() {
                        task.cancel();
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                let op = task.finish().map_err(|e| e.to_string())?;
                if kind == "glb"
                    && !motion
                    && let Op::Imported(_, file) = &op
                {
                    scene::validate_glb(file)?;
                }
                if let Op::Imported(_, file) = &op {
                    validate(file)?;
                }
                Ok(vec![op])
            },
        )
    }
    pub(super) fn enqueue(
        &mut self,
        name: &str,
        import: Option<Import>,
        work: impl FnOnce(Progress) -> Result<Vec<Op>, String> + Send + 'static,
    ) {
        let progress = Progress {
            status: Arc::new(Mutex::new((name.into(), None))),
            stop: Arc::default(),
        };
        let (tx, result) = mpsc::channel();
        let worker = progress.clone();
        let run = move || {
            let _ = tx.send(work(worker));
        };
        let pending: Option<Box<dyn FnOnce() + Send>> =
            if matches!(import, Some(Import::Photo(..) | Import::Svg(..))) {
                Some(Box::new(run))
            } else {
                if let Err(e) = std::thread::Builder::new().spawn(run) {
                    self.error = format!("「{name}」を開始できません。{e}");
                    return;
                }
                None
            };
        self.jobs.push(Job {
            pending,
            start: Instant::now(),
            project_id: self.editor.project().project_id.clone(),
            import,
            progress,
            result,
        });
    }
    pub(super) fn poll_jobs(&mut self, ctx: &Context) {
        if self.jobs.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let active = self
            .jobs
            .iter()
            .filter(|j| {
                matches!(j.import, Some(Import::Photo(..) | Import::Svg(..))) && j.pending.is_none()
            })
            .count();
        for job in self
            .jobs
            .iter_mut()
            .filter(|j| j.pending.is_some())
            .take(4usize.saturating_sub(active))
        {
            if let Some(run) = job.pending.take()
                && !job.progress.cancelled()
            {
                let _ = std::thread::Builder::new().spawn(run);
            }
        }
        if self.previewing()
            || self.painting
            || self.state.drawing.drag.is_some()
            || self.state.owner.is_some()
        {
            return;
        }
        let started = Instant::now();
        for i in (0..self.jobs.len()).rev() {
            if matches!(
                self.jobs[i].import,
                Some(Import::Photo(..) | Import::Svg(..))
            ) && started.elapsed() >= Duration::from_millis(5)
            {
                ctx.request_repaint();
                break;
            }
            let result = match self.jobs[i].result.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => Err("処理が中断されました".into()),
            };
            let mut job = self.jobs.remove(i);
            if job.progress.cancelled() {
                continue;
            }
            let name = job.progress.status.lock().unwrap().0.clone();
            match result {
                Ok(_) if job.project_id != self.editor.project().project_id => {
                    self.error = format!("「{name}」の反映に失敗しました。別の作品を開いています。")
                }
                Ok(mut ops) => {
                    if matches!(job.import, Some(Import::Sequence(_))) {
                        if let Some(Import::Sequence(place)) = job.import.take() {
                            place(self, ops);
                        }
                        continue;
                    }
                    if let Some(Import::Svg(anchor, ready)) = &job.import {
                        if let Ok(pic) = ready.try_recv() {
                            drawing::place_svg(self, *anchor, ops, pic);
                        } else {
                            self.error =
                                format!("{name}に失敗しました。SVGを保存し直してください。")
                        }
                        ctx.request_repaint();
                        continue;
                    }
                    if let Some(Import::Psd {
                        anchor,
                        stage,
                        group,
                        ready,
                    }) = &job.import
                    {
                        let result = ready
                            .try_recv()
                            .map_err(|_| "PSDを保存し直してください。")
                            .and_then(|data| data.apply(&mut self.editor, *stage, *anchor, *group));
                        match result {
                            Ok(()) => {
                                self.changed();
                                if group.is_none() {
                                    self.draw_tool("選択");
                                }
                            }
                            Err(e) => self.error = e.into(),
                        }
                        continue;
                    }
                    // 同時に始めた取り込みでも、確定の順に未使用の番号を割り当てる。
                    let imported = if let (Some(action), [Op::Imported(item, _)]) =
                        (job.import.take(), ops.as_mut_slice())
                    {
                        item.id = self.editor.project().next_id(theo_core::Kind::Asset);
                        let id = item.id;
                        match action {
                            Import::Svg(..) => unreachable!(),
                            Import::Photo(anchor, dimensions) => {
                                if let Ok(Some(dim)) = dimensions.try_recv() {
                                    drawing::place_photo_asset(self, anchor, ops, id, dim, None);
                                } else {
                                    self.error = format!(
                                        "{name}に失敗しました。PNGかJPEGで保存し直してください。"
                                    );
                                }
                                ctx.request_repaint();
                                continue;
                            }
                            Import::Sequence(_) => unreachable!(),
                            Import::Psd { .. } => unreachable!(),
                            Import::Motion(target, time, above) => {
                                motion::bands::imported(self, target, time, above, ops.remove(0));
                                continue;
                            }
                            Import::Model => {
                                scene::place_model(self, ops);
                                continue;
                            }
                            Import::Place(run, pos) => Some((run, pos, id)),
                            Import::Environment(stage) => {
                                scene::assign_environment(
                                    self.editor.project(),
                                    stage,
                                    id,
                                    &mut ops,
                                );
                                None
                            }
                            Import::Assign(targets) => {
                                ops.extend(
                                    targets
                                        .into_iter()
                                        .map(|a| Op::Set(a, theo_core::Value::Ref(Some(id)))),
                                );
                                None
                            }
                        }
                    } else {
                        None
                    };
                    let revision = self.editor.project().revision;
                    match self.editor.manual(ops) {
                        Ok(()) => {
                            if revision != self.editor.project().revision {
                                self.changed()
                            }
                            if let Some((run, pos, id)) = imported {
                                run(self, incoming::Input::Asset(id), pos)
                            }
                        }
                        Err(e) => self.error = format!("「{name}」の反映に失敗しました。{e}"),
                    }
                }
                // 理由の側にファイル名がある時は、そのまま出す。
                Err(e) if e.starts_with('「') => self.error = e,
                // 取り込みの名前には、もうファイル名の括弧が付いている。
                Err(e) if name.starts_with('「') => {
                    self.error = format!("{name}に失敗しました。{e}")
                }
                Err(e) => self.error = format!("「{name}」に失敗しました。{e}"),
            }
        }
    }
    pub(super) fn job_list(&self, ui: &mut Ui) {
        for job in &self.jobs {
            let (name, fraction) = job.progress.status.lock().unwrap().clone();
            ui.horizontal(|ui| {
                if matches!(&job.import, Some(Import::Psd { .. })) {
                    ui.add(
                        ProgressBar::new(fraction.unwrap_or(0.15))
                            .desired_width(140.)
                            .animate(true),
                    );
                    if ui.button("中止").clicked() {
                        job.progress.stop.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                ui.label(format!("{name}　{}秒", job.start.elapsed().as_secs()));
                if let Some(v) = fraction {
                    ui.add(ProgressBar::new(v).desired_width(110.).show_percentage());
                }
                if job.progress.cancelled() {
                    ui.label("取りやめています");
                } else if ui.button("取りやめる").clicked() {
                    job.progress.stop.store(true, Ordering::Relaxed)
                }
            });
        }
    }
}
