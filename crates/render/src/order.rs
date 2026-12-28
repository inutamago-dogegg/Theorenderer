use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

// 別の Device でも同じソフト描画器を使う。期限は画面が閉じた場合の保険。
static CPU: Mutex<Option<Instant>> = Mutex::new(None);
static REDRAW: AtomicBool = AtomicBool::new(false);
static WAIT: AtomicBool = AtomicBool::new(false);
/// 試験では一つのプロセスで多くの画面が同時に動く。飛ばさずに順番を待たせる。
#[doc(hidden)]
pub fn wait_in_tests() {
    WAIT.store(true, Ordering::Relaxed);
}

pub(crate) struct Turn(Option<MutexGuard<'static, Option<Instant>>>);

pub(crate) fn background(cpu: bool) -> Turn {
    if !cpu {
        return Turn(None);
    }
    loop {
        let mut turn = CPU.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(until) = *turn
            && let Some(left) = until.checked_duration_since(Instant::now())
        {
            drop(turn);
            std::thread::sleep(left);
            continue;
        }
        *turn = None;
        return Turn(Some(turn));
    }
}

pub(crate) fn screen(cpu: bool) -> Option<Turn> {
    if !cpu {
        return Some(Turn(None));
    }
    if WAIT.load(Ordering::Relaxed) {
        let mut turn = CPU.lock().unwrap_or_else(|e| e.into_inner());
        *turn = None;
        return Some(Turn(Some(turn)));
    }
    let mut turn = match CPU.try_lock() {
        Ok(turn) => turn,
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
        Err(TryLockError::WouldBlock) => {
            REDRAW.store(true, Ordering::Relaxed);
            return None;
        }
    };
    REDRAW.store(false, Ordering::Relaxed);
    *turn = None;
    Some(Turn(Some(turn)))
}

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(turn) = &mut self.0
            && REDRAW.swap(false, Ordering::Relaxed)
        {
            **turn = Some(Instant::now() + Duration::from_millis(17));
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Renderer;
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::Duration;
    use theo_core::Project;
    use wgpu::*;

    #[test]
    fn screen_skips_busy_export_then_shows_latest_edit() {
        thread_local! {
            static PAUSE: Cell<Option<Box<dyn FnOnce()>>> = const { Cell::new(None) };
        }
        let mut screen = Renderer::new().unwrap();
        screen.cpu = true;
        let mut art = Project::new("試写".into(), 2, 1).unwrap();
        art.white = false;
        let (started, busy) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let export = std::thread::spawn(move || {
            let mut writer = Renderer::new().unwrap();
            writer.cpu = true;
            PAUSE.with(|slot| {
                slot.set(Some(Box::new(move || {
                    started.send(()).unwrap();
                    paused.recv_timeout(Duration::from_secs(10)).unwrap();
                })))
            });
            writer.register(|_, _| {
                if let Some(pause) = PAUSE.with(Cell::take) {
                    pause();
                }
                Ok(())
            });
            writer
                .frame(&Project::new("出力".into(), 2, 1).unwrap(), 0.)
                .unwrap()
        });
        busy.recv().unwrap();
        assert!(screen.try_screen(&art, false).is_none());
        art.white = true;
        resume.send(()).unwrap();
        export.join().unwrap();

        // 並行する別の試験が描いていれば、画面と同様に再試行する。
        let tex = loop {
            if let Some(result) = screen.try_screen(&art, false) {
                break result.unwrap();
            }
            std::thread::yield_now();
        };
        let _turn = super::background(true);
        let buf = screen.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 8,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = screen.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buf,
                layout: Default::default(),
            },
            tex.size(),
        );
        screen.queue.submit([enc.finish()]);
        buf.slice(..).map_async(MapMode::Read, |s| s.unwrap());
        screen.device.poll(PollType::wait_indefinitely()).unwrap();
        assert_eq!(&buf.slice(..).get_mapped_range().unwrap()[..], &[255; 8]);
    }

    #[test]
    fn serialized_export_preserves_pixels() {
        let mut renderer = Renderer::new().unwrap();
        let mut art = Project::new("色".into(), 64, 48).unwrap();
        art.white = false;
        let mut editor = theo_core::Editor::new(art);
        editor.workspace().brush.color = [29, 125, 214];
        editor.begin([12., 14.]).unwrap();
        editor.line([44., 32.]).unwrap();
        editor.finish(false);
        let art = editor.project();
        let expected = {
            let _turn = super::background(renderer.cpu);
            renderer
                .pixels(art, art.selected_stage(), 0.0.into())
                .unwrap()
        };
        assert!(
            expected
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        );
        renderer.cpu = true;
        renderer.release_images();
        assert_eq!(renderer.frame(art, 0.).unwrap(), expected);
    }
}
