use super::*;
pub use manifold_rust::cancel::CancelToken as StopShape;
use std::cell::RefCell;

pub struct PreviewScene {
    key: (u64, Id, theo_core::Time),
    scene: Scene,
}
impl PreviewScene {
    pub fn get(&self, f: &Frame) -> Option<&Scene> {
        (self.key == (f.render_stamp(), f.stage, f.time)).then_some(&self.scene)
    }
}
struct Capture {
    stop: StopShape,
    stage: Id,
    result: Option<PreviewScene>,
}
// 画面の中断と途中結果は書き出しに持ち込まない。
thread_local! {
    static ACTIVE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}
pub fn with_preview<T>(
    stage: Id,
    stop: StopShape,
    draw: impl FnOnce() -> T,
) -> (T, Option<PreviewScene>) {
    ACTIVE.replace(Some(Capture {
        stop,
        stage,
        result: None,
    }));
    let result = draw();
    (result, ACTIVE.take().and_then(|c| c.result))
}
pub(super) fn cancelled() -> bool {
    ACTIVE.with_borrow(|c| c.as_ref().is_some_and(|c| c.stop.is_cancelled()))
}
pub(super) fn stop() -> Option<StopShape> {
    ACTIVE.with_borrow(|c| c.as_ref().map(|c| c.stop.clone()))
}
pub(super) fn remember(f: &Frame, scene: &Scene) {
    ACTIVE.with_borrow_mut(|c| {
        if let Some(c) = c
            && c.stage == f.stage
        {
            c.result = Some(PreviewScene {
                key: (f.render_stamp(), f.stage, f.time),
                scene: scene.clone(),
            });
        }
    });
}
impl Scene {
    pub fn with_camera(
        &self,
        f: &Frame,
        width: u32,
        height: u32,
        settings: &HashMap<theo_core::Addr, Value>,
    ) -> Result<Self> {
        let mut side = self.clone();
        (side.view, side.projection) = camera_matrices(f, width, height, settings)?;
        Ok(side)
    }
}
