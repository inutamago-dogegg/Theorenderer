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
pub struct Job {
    start: Instant,
    revision: u64,
    progress: Progress,
    result: mpsc::Receiver<Result<Vec<Op>, String>>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.progress.stop.store(true, Ordering::Relaxed)
    }
}
impl Doc {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn start_job(
        &mut self,
        name: &str,
        work: impl FnOnce(Progress) -> Result<Vec<Op>, String> + Send + 'static,
    ) {
        let progress = Progress {
            status: Arc::new(Mutex::new((name.into(), None))),
            stop: Arc::default(),
        };
        let (tx, result) = mpsc::channel();
        let worker = progress.clone();
        match std::thread::Builder::new().spawn(move || {
            let _ = tx.send(work(worker));
        }) {
            Ok(_) => self.jobs.push(Job {
                start: Instant::now(),
                revision: self.revision,
                progress,
                result,
            }),
            Err(e) => {
                self.error = format!(
                    "「{name}」を開始できません。{e}。作品は変わっていません。もう一度お試しください。"
                )
            }
        }
    }
    pub(super) fn poll_jobs(&mut self, ctx: &Context) {
        if self.jobs.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        if self.painting || self.state.owner.is_some() {
            return;
        }
        for i in (0..self.jobs.len()).rev() {
            let result = match self.jobs[i].result.try_recv() {
                Ok(r) => r,
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => Err("処理が中断されました".into()),
            };
            let job = self.jobs.remove(i);
            if job.progress.cancelled() {
                continue;
            }
            let name = job.progress.status.lock().unwrap().0.clone();
            match result {
                Ok(ops) if self.revision == job.revision => self.apply_ops(ops),
                Ok(_) => {
                    self.error = format!(
                        "「{name}」の途中で作品が変わったため、結果を反映しませんでした。編集は残っています。もう一度実行してください。"
                    )
                }
                Err(e) => {
                    self.error = format!(
                        "「{name}」に失敗しました。{e}。作品は変わっていません。もう一度お試しください。"
                    )
                }
            }
        }
    }
    pub(super) fn job_list(&self, ui: &mut Ui) {
        for job in &self.jobs {
            let (name, fraction) = job.progress.status.lock().unwrap().clone();
            ui.horizontal(|ui| {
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
