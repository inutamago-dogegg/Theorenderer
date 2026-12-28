use super::*;
use std::sync::mpsc::{self, RecvTimeoutError};

pub(in crate::ui::references) struct Background {
    song: Listening,
    current: Option<KeyId>,
    reading: Option<external::Reading>,
}

impl State {
    pub(in crate::ui::references) fn put_aside(&mut self) {
        let song = std::mem::take(&mut self.song);
        if song.active {
            self.background = Some(Background {
                song,
                current: self.current,
                reading: self.reading.take(),
            });
        }
    }

    fn return_to_song(&mut self) {
        if let Some(bg) = self.background.take() {
            if let Some(id) = bg.current {
                self.select(id);
            }
            self.reading = bg.reading;
            self.song = bg.song;
        }
    }
}

// 行には再生位置を出さない。再生状態か原本が変わった時だけ描き直す。
pub(super) struct Watch {
    _cancel: mpsc::Sender<()>,
    problem: mpsc::Receiver<&'static str>,
    reason: Option<&'static str>,
}
impl Watch {
    fn start(ctx: Context, key: String, player: &Arc<Player>) -> Self {
        let (cancel, end) = mpsc::channel();
        let (report, problem) = mpsc::channel();
        let weak = Arc::downgrade(player);
        thread::spawn(move || {
            let mut previous = None;
            let mut next = std::time::Instant::now();
            while let Some(player) = weak.upgrade() {
                let status = player.status();
                let now = (status.playing, status.error);
                if previous != Some(now) {
                    previous = Some(now);
                    ctx.request_repaint();
                }
                if std::time::Instant::now() >= next {
                    next = std::time::Instant::now() + Duration::from_secs(2);
                    if let Ok(shelf) = storage::clips::open_shelf()
                        && clips::original(&shelf, &key).is_err()
                    {
                        let _ = player.send(Command::Stop);
                        let hidden = shelf
                            .list()
                            .is_ok_and(|l| l.items.iter().any(|i| i.id == key && i.removed));
                        let _ = report.send(if hidden {
                            "棚から隠した曲です"
                        } else {
                            "原本が見つかりません"
                        });
                        ctx.request_repaint();
                        break;
                    }
                }
                drop(player);
                if end.recv_timeout(Duration::from_millis(150)) != Err(RecvTimeoutError::Timeout) {
                    break;
                }
            }
        });
        Self {
            _cancel: cancel,
            problem,
            reason: None,
        }
    }
}

pub(in crate::ui::references) fn draw_bar(d: &mut Doc, ui: &Ui) {
    let blocked = d.painting || d.state.owner.is_some();
    let s = &mut d.state.references;
    let (l, id) = match &mut s.background {
        Some(bg) => (&mut bg.song, bg.current),
        None => (&mut s.song, s.current),
    };
    if !l.active {
        return;
    }
    if let Some(player) = l.track.as_ref().and_then(|t| t.player.as_ref()) {
        l.watch
            .get_or_insert_with(|| Watch::start(ui.ctx().clone(), l.key.clone(), player));
        if let Some(status) = player.try_status() {
            l.status = status;
        }
    }
    let Some(watch) = &mut l.watch else { return };
    if let Ok(reason) = watch.problem.try_recv() {
        watch.reason = Some(reason);
    }
    if l.addition.is_none()
        && watch.reason.is_none()
        && let Some(id) = id
        && !d
            .editor
            .project()
            .item(id)
            .is_ok_and(|i| clips::clip(i) == Some(l.key.as_str()) && !clips::hidden(i))
    {
        watch.reason = Some("資料から外れた曲です");
    }
    if let Some(message) = watch.reason
        && let Some(track) = l.track.take()
    {
        if let Some(player) = &track.player {
            let _ = player.send(Command::Stop);
        }
        l.status.playing = false;
        l.error = format!("{message}。記録は残っています。棚の原本を確認してください");
        thread::spawn(move || drop(track));
    }
    let reason = watch.reason.or_else(|| {
        l.status.error.map(|e| match e {
            Error::Disconnected | Error::NoDevice | Error::Output => {
                "音を出す機器を確認してください"
            }
            _ => "曲を再生できません",
        })
    });
    let range = l
        .range
        .filter(|(a, b)| a < b)
        .map(|(a, b)| format!("繰り返し {a:.3}〜{b:.3} 秒"));
    let width = (ui.max_rect().width() - 12.).clamp(1., 660.);
    let mut back = false;
    let mut close = false;
    let mut toggle = false;
    let mut restart = false;
    Area::new(Id::unique("listening"))
        .order(Order::Foreground)
        .movable(false)
        .fade_in(false)
        .pivot(Align2::CENTER_BOTTOM)
        .fixed_pos(ui.max_rect().center_bottom() - vec2(0., 4.))
        .default_size(vec2(width, 36.))
        .show(ui.ctx(), |ui| {
            ui.set_width(width);
            Frame::popup(ui.style()).inner_margin(5).show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 5.;
                ui.spacing_mut().interact_size.y = 25.;
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 25.),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        // Space は絵の再生に残す。
                        let pressed = |r: Response, name: &str| {
                            r.ctx.accesskit_node_builder(r.id, |n| n.set_label(name));
                            !blocked && r.clicked() && !r.ctx.input(|i| i.key_pressed(Key::Space))
                        };
                        close = pressed(ui.button("閉じる"), "曲を閉じる");
                        if let Some(reason) = reason {
                            ui.label(reason);
                        } else {
                            if let Some(label) = range {
                                ui.add(Label::new(RichText::new(label).small()).extend());
                            }
                            restart = pressed(ui.button("はじめから"), "曲をはじめから");
                            let label = if l.status.playing {
                                "止める"
                            } else {
                                "続ける"
                            };
                            toggle = pressed(ui.button(label), &format!("曲を{label}"));
                        }
                        let size = vec2(ui.available_width().max(1.), 25.);
                        back = pressed(
                            ui.add_sized(size, Button::new(&l.title).truncate())
                                .on_hover_text(&l.title),
                            "資料の曲へ戻る",
                        );
                    },
                );
            });
        });
    if close {
        ui.ctx().request_repaint();
        l.stop();
        l.active = false;
        l.watch = None;
        s.background = None;
    } else if restart {
        l.play(l.range.map_or(0., |r| r.0));
    } else if toggle {
        if l.status.playing {
            l.stop();
        } else {
            if l.status
                .info
                .as_ref()
                .and_then(|i| i.frames)
                .is_some_and(|n| l.status.position >= n)
            {
                l.send(Command::Seek(0));
            }
            l.send(Command::Play);
        }
    } else if back {
        ui.ctx().request_repaint();
        s.return_to_song();
        d.visit("references");
    }
}
