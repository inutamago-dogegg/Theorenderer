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

    pub(in crate::ui::references) fn resume_selected_song(&mut self, id: KeyId) {
        if self
            .background
            .as_ref()
            .is_some_and(|bg| bg.reading.is_none() && bg.current == Some(id))
            && let Some(bg) = self.background.take()
        {
            self.song = bg.song;
        }
    }

    pub(in crate::ui::references) fn resume_shelf_song(&mut self, key: &str) -> bool {
        if self.song.active && self.song.key == key && self.reading.is_some() {
            return true;
        }
        if self
            .background
            .as_ref()
            .is_some_and(|bg| bg.reading.is_some() && bg.song.key == key)
        {
            self.return_to_song();
            return true;
        }
        false
    }

    fn return_to_song(&mut self) {
        if let Some(bg) = self.background.take() {
            if bg.reading.is_none()
                && let Some(id) = bg.current
            {
                self.select(id);
            }
            self.reading = bg.reading;
            self.song = bg.song;
        }
    }
}

// 原本の確認は描画スレッドの外で行う。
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
                    let shelf = storage::clips::open_shelf();
                    if !shelf
                        .as_ref()
                        .is_ok_and(|s| clips::original(s, &key).is_ok())
                    {
                        let _ = player.send(Command::Stop);
                        let _ = report.send(if shelf.is_err() {
                            "棚を開けません"
                        } else if shelf.is_ok_and(|s| {
                            s.list()
                                .is_ok_and(|l| l.items.iter().any(|i| i.id == key && i.removed))
                        }) {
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
    let beside = d
        .state
        .references
        .beside
        .is_some_and(|n| n + 1 >= ui.ctx().cumulative_frame_nr());
    let foreground =
        (d.screen_id() == "references" || beside) && d.state.references.background.is_none();
    let blocked = d.painting || d.state.owner.is_some() || ui.ctx().text_edit_focused();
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
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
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
        l.error = message.into();
        thread::spawn(move || drop(track));
    }
    if foreground {
        return;
    }
    let reason = watch.reason.or_else(|| {
        l.status.error.map(|e| match e {
            Error::Disconnected | Error::NoDevice | Error::Output => "再生機器がありません",
            _ => "曲を再生できません",
        })
    });
    if l.status.playing {
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
    let rate = l.track.as_ref().map_or(1., |t| t.rate.max(1) as f64);
    let length = l.track.as_ref().and_then(|t| t.length).filter(|n| *n > 0.);
    let mut seek = None;
    let width = (ui.max_rect().width() - 12.).clamp(1., 660.);
    let mut back = false;
    let mut close = false;
    let mut toggle = false;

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

                        close = pressed(icon(ui, Icon::Close, "曲を閉じる", false), "曲を閉じる");
                        let room = ui.available_width();
                        if let Some(reason) = reason {
                            ui.label(reason);
                        } else if let Some(len) = length {
                            let (r, hit) = ui.allocate_exact_size(
                                vec2((room * 0.46).max(24.), 25.),
                                Sense::click(),
                            );
                            hit.widget_info(|| {
                                WidgetInfo::labeled(Role::Button, true, "曲の再生位置")
                            });
                            let hit = hit
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("曲の再生位置");
                            let rail = r.shrink2(vec2(5., 0.));
                            let x = |t: f64| {
                                rail.left() + rail.width() * (t / len).clamp(0., 1.) as f32
                            };
                            let y = r.center().y;
                            let p = ui.painter();
                            p.line_segment(
                                [rail.left_center(), rail.right_center()],
                                Stroke::new(3., Color32::GRAY),
                            );
                            if let Some((a, b)) = l.range {
                                p.line_segment(
                                    [pos2(x(a), y), pos2(x(b), y)],
                                    Stroke::new(5., Color32::from_rgb(30, 124, 134)),
                                );
                            }
                            p.circle_filled(pos2(x(l.status.position as f64 / rate), y), 5., RED);
                            if !blocked
                                && hit.clicked()
                                && let Some(pos) = hit.interact_pointer_pos()
                            {
                                seek = Some(
                                    (((pos.x - rail.left()) / rail.width()).clamp(0., 1.) as f64)
                                        * len,
                                );
                            }
                        }
                        let size = vec2((ui.available_width() - 36.).max(1.), 25.);
                        back = pressed(
                            ui.add_sized(
                                size,
                                Button::new((l.title.as_str(), eframe::egui::Atom::grow()))
                                    .frame_when_inactive(false)
                                    .truncate(),
                            )
                            .on_hover_text(&l.title),
                            "資料の曲へ戻る",
                        );
                        if reason.is_none() {
                            let name = if l.status.playing {
                                "曲を止める"
                            } else {
                                "曲を続ける"
                            };
                            toggle = pressed(transport(ui, l.status.playing, true), name);
                        }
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
    } else if let Some(t) = seek {
        if l.repeating && l.range.is_some_and(|(a, b)| t < a || t >= b) {
            l.repeating = false;
            l.sync_repeat();
        }
        l.send(Command::Seek((t * rate).round() as u64));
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
