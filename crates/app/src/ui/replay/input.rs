use super::*;
use ::windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    Graphics::Gdi::ClientToScreen,
    UI::{
        Controls::{
            CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
            POINTER_FEEDBACK_NONE, POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
        },
        Input::{Ime::*, KeyboardAndMouse::*, Pointer::*},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, PEN_FLAG_BARREL, PEN_FLAG_ERASER,
            PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, PT_PEN, PostMessageW, WM_KEYDOWN, WM_KEYUP,
            WindowFromPoint,
        },
    },
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Pen(i32, u32),
    Mouse,
    Place,
    Compose(&'static str),
    Verify(&'static str),
}
use Action::*;

pub(super) fn steps(v: &mut Vec<Step>) {
    new_work(v);
    v.extend([
        Press(Key::B),
        Input(Pen(0, 0)),
        Stroke(100),
        Input(Mouse),
        Input(Pen(-100, 0)),
        Input(Pen(200, PEN_FLAG_BARREL)),
        Input(Pen(-200, PEN_FLAG_ERASER | PEN_FLAG_INVERTED)),
    ]);
    for (label, open) in [
        ("作品名", vec![Double("project-title")]),
        ("層名", vec![Double("row"), Focus]),
        ("操作検索", vec![Press(Key::K)]),
        ("絵の文字", vec![Press(Key::T), Input(Place)]),
        (
            "資料の言葉",
            vec![
                Press(Key::B),
                Press(Key::Num2),
                Check("資料", |d| d.screen_id() == "references"),
                PasteReference,
                Check("貼り付け", |d| d.state.references.picture_ready()),
                Click("資料の言葉"),
            ],
        ),
        ("依頼", vec![Click("AIに頼む"), Click("依頼文")]),
    ] {
        v.extend(open);
        v.extend([
            Input(Compose(label)),
            Input(Verify(label)),
            Press(Key::Escape),
        ]);
        if label == "資料の言葉" {
            v.extend([
                Press(Key::Escape),
                Check("制作", |d| d.screen_id() == "canvas"),
            ]);
        }
    }
    v.push(Close);
}

pub(super) fn active_test_window() -> Option<HWND> {
    unsafe {
        let w = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        (pid == std::process::id() && w == GetActiveWindow()).then_some(w)
    }
}

pub(super) fn foreground() -> HWND {
    active_test_window().expect("試験窓が前面にありません")
}

struct Device(HSYNTHETICPOINTERDEVICE);
impl Drop for Device {
    fn drop(&mut self) {
        unsafe { DestroySyntheticPointerDevice(self.0) }
    }
}

#[derive(Default)]
pub(super) struct Probe {
    pub(super) window_ready: bool,
    pub(super) waiting_for_window: bool,
    pub(super) native: bool,
    device: Option<Device>,
    sent: usize,
    received: usize,
    ended: bool,
    stage: usize,
    pub(super) recorded: bool,
    pub(super) tool: Option<(&'static str, bool, bool, u64)>,
    preedit: bool,
    committed: bool,
    tried: bool,
}
impl Probe {
    pub(super) fn receive(&mut self, i: &mut RawInput) {
        i.events.retain(|e| match e {
            Event::Touch { phase, .. } if self.device.is_some() => {
                if *phase == TouchPhase::End {
                    self.ended = true;
                } else {
                    self.received += 1;
                }
                true
            }
            Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone => {
                self.device.is_some()
            }
            Event::Ime(ImeEvent::Preedit { text, .. }) => {
                self.preedit |= !text.is_empty();
                true
            }
            Event::Ime(ImeEvent::Commit(t)) => {
                if t.is_empty() {
                    return true;
                }
                assert!(!self.committed);
                self.committed = true;
                true
            }
            _ => false,
        });
    }

    fn inject(&mut self, pos: Pos2, flags: POINTER_FLAGS, pressure: u32, buttons: u32) {
        unsafe {
            let w = foreground();
            let mut pt = POINT {
                x: pos.x.round() as i32,
                y: pos.y.round() as i32,
            };
            ClientToScreen(w, &mut pt).ok().unwrap();
            let pen = POINTER_PEN_INFO {
                pointerInfo: POINTER_INFO {
                    pointerType: PT_PEN,
                    pointerId: 1,
                    pointerFlags: flags,
                    ptPixelLocation: pt,
                    ..Default::default()
                },
                penFlags: buttons,
                penMask: PEN_MASK_PRESSURE,
                pressure,
                ..Default::default()
            };
            let info = POINTER_TYPE_INFO {
                r#type: PT_PEN,
                Anonymous: POINTER_TYPE_INFO_0 { penInfo: pen },
            };
            assert_eq!(WindowFromPoint(pt), w);
            assert_eq!(foreground(), w);
            InjectSyntheticPointerInput(self.device.as_ref().unwrap().0, &[info]).unwrap();
        }
    }
}

fn key_events(key: Key, modifiers: Modifiers) -> Vec<Event> {
    [true, false]
        .map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        })
        .to_vec()
}

fn post(key: VIRTUAL_KEY, scan: usize) {
    for (msg, bits) in [(WM_KEYDOWN, 0), (WM_KEYUP, 0xc0000000usize)] {
        unsafe {
            PostMessageW(
                Some(foreground()),
                msg,
                WPARAM(key.0 as usize),
                LPARAM((bits | scan << 16 | 1) as isize),
            )
            .unwrap()
        }
    }
}

fn japanese_open() -> bool {
    unsafe {
        let w = foreground();
        if GetKeyboardLayout(0).0 as usize & 0xffff != 0x411 {
            return false;
        }
        let im = ImmGetContext(w);
        if im.0.is_null() {
            return false;
        }
        let open = ImmGetOpenStatus(im).as_bool();
        assert!(ImmReleaseContext(w, im).as_bool());
        open
    }
}

fn width(d: &Doc, x: i32, y: i32) -> usize {
    let p = d.editor.project();
    let (w, h) = p.size();
    (-22..=22)
        .filter(|dy| {
            p.layers()[0].pixel((w as i32 / 2 + x) as u32, (h as i32 / 2 + y + dy) as u32)[3] >= 128
        })
        .count()
}

impl Run {
    pub(super) fn log_input(&self, line: String) {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path("results.txt"))
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }

    pub(super) fn input_step(&mut self, action: Action, s: &Studio, c: &Context) -> bool {
        let d = s.doc.as_ref().unwrap();
        let w = &d.editor.project().workspace;
        let center = d.rect.center() + Vec2::from(w.pan);
        let field = c
            .data_mut(|data| data.remove_temp::<(&'static str, String)>(Id::unique("input-field")));
        let p = &mut self.probe;
        match action {
            Place => self.drag(center, center, PointerButton::Primary),
            Mouse => {
                if !ready(d) {
                    return false;
                }
                let n = width(d, 0, 100);
                self.log_input(format!("マウス {n}px"));
                assert!(n.abs_diff(w.brush.diameter.round() as usize) <= 1);
            }
            Pen(y, buttons) => {
                let fast = y == -100;
                let at = |i: usize| center + vec2(i as f32 * 4. - 80., y as f32 * w.zoom);
                if p.device.is_none() {
                    if !ready(d) {
                        return false;
                    }
                    assert!((c.pixels_per_point() - 1.).abs() < 0.001);
                    assert!(d.rect.contains(at(0)) && d.rect.contains(at(40)));
                    p.device = Some(Device(unsafe {
                        CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_NONE).unwrap()
                    }));
                    p.native = true;
                    p.inject(
                        at(0),
                        POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE,
                        0,
                        buttons,
                    );
                    return false;
                }
                if p.stage == 0 {
                    if p.received == 0 {
                        return false;
                    }
                    assert!(!d.painting && width(d, (-80. / w.zoom).round() as i32, y) == 0);
                    p.received = 0;
                    p.stage = 1;
                    c.data_mut(|data| data.insert_temp(Id::unique("pen-samples"), 0usize));
                }
                if p.sent < 41 {
                    if p.sent > 0 && p.received == 0 {
                        return false;
                    }
                    if !fast && p.received < p.sent {
                        return false;
                    }
                    let end = if fast && p.sent > 0 { 41 } else { p.sent + 1 };
                    while p.sent < end {
                        let i = p.sent;
                        let phase = if i == 0 {
                            POINTER_FLAG_DOWN
                        } else {
                            POINTER_FLAG_UPDATE
                        };
                        p.inject(
                            at(i),
                            phase | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
                            if (13..28).contains(&i) { 1024 } else { 256 },
                            buttons,
                        );
                        p.sent += 1;
                    }
                    return false;
                }
                if p.stage == 1 {
                    if !fast && p.received < p.sent {
                        return false;
                    }
                    p.inject(at(40), POINTER_FLAG_UP, 0, buttons);
                    p.stage = 2;
                    return false;
                }
                if !p.ended || !ready(d) {
                    return false;
                }
                let samples = c
                    .data_mut(|data| data.remove_temp::<usize>(Id::unique("pen-samples")))
                    .unwrap();
                let span = (55. / w.zoom) as i32;
                let inside = (77. / w.zoom) as i32;
                let widths = [-span, 0, span].map(|x| width(d, x, y));
                let line = format!(
                    "浮かせた時の描画なし y={y} ボタン={buttons} 送信={} 受信={} 筆={samples} 幅={widths:?}px 消しゴム={}",
                    p.sent, p.received, w.brush.erase
                );
                *p = Probe::default();
                self.log_input(line);
                if buttons == 0 {
                    assert!((-inside..=inside).all(|x| width(d, x, y) > 0));
                    if fast {
                        assert_eq!(samples, 41)
                    } else {
                        assert!(widths[1] > widths[0] && widths[1] > widths[2])
                    }
                }
            }

            Compose(label) => {
                if field.as_ref().is_none_or(|f| f.0 != label) || !c.output(|o| o.ime.is_some()) {
                    return false;
                }
                CHECKING_IME.set(true);
                if !p.tried {
                    p.tried = true;
                    if japanese_open() {
                        p.native = true;
                        post(VK_A, 0x1e);
                        return false;
                    }
                }
                if p.native {
                    if p.preedit && p.stage == 0 {
                        post(VK_RETURN, 0x1c);
                        p.stage = 1;
                        return false;
                    }
                    if !p.committed && self.start.elapsed() < Duration::from_secs(3) {
                        return false;
                    }
                    assert!(!p.preedit || p.committed, "IMEの確定が届きません");
                    p.native = false;
                }
                let native = p.preedit && p.committed;
                p.tool = Some((
                    d.state.drawing.mode,
                    w.brush.erase,
                    d.state.playing,
                    d.revision,
                ));
                self.queue
                    .push_back(key_events(Key::A, Modifiers::CTRL | Modifiers::COMMAND));
                self.queue.push_back(vec![Event::Ime(ImeEvent::Preedit {
                    text: "そら".into(),
                    active_range_chars: Some(0..2),
                })]);
                for key in [
                    Key::Enter,
                    Key::Space,
                    Key::Escape,
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                    Key::B,
                    Key::E,
                    Key::Z,
                    Key::S,
                ] {
                    let mods = if key == Key::S {
                        Modifiers::CTRL | Modifiers::COMMAND
                    } else {
                        Modifiers::NONE
                    };
                    self.queue.push_back(key_events(key, mods));
                }
                let mut commit = vec![Event::Ime(ImeEvent::Commit("空".into()))];
                commit.extend(key_events(Key::Enter, Modifiers::NONE));
                self.queue.push_back(commit);
                self.log_input(format!(
                    "{label} 窓のキーからIME確定={native} 変換中の操作はegui入力"
                ));
            }
            Verify(label) => {
                assert!(p.recorded);
                CHECKING_IME.set(false);
                assert_eq!(field, Some((label, "空".to_owned())));
                assert_eq!(
                    p.tool,
                    Some((
                        d.state.drawing.mode,
                        w.brush.erase,
                        d.state.playing,
                        d.revision
                    ))
                );
                if label == "依頼" {
                    assert!(d.state.compare.ask.open && d.state.compare.ask.answer.is_empty())
                }
                *p = Probe::default();
                let (rect, cursor) = c.output(|o| {
                    let ime = o.ime.as_ref().unwrap();
                    (ime.rect, ime.cursor_rect)
                });
                self.log_input(format!(
                    "{label} 欄={rect:?} 候補位置={cursor:?} 倍率={}",
                    c.pixels_per_point()
                ));
                assert!(
                    rect.expand(2.).contains(cursor.center())
                        && c.content_rect().contains(cursor.center())
                );
            }
        }
        true
    }
}
