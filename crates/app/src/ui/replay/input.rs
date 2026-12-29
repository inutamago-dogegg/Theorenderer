use super::*;
use ::windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::ClientToScreen,
    UI::{
        Controls::{
            CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
            POINTER_FEEDBACK_NONE, POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
        },
        Input::{Ime::*, KeyboardAndMouse::*, Pointer::*},
        WindowsAndMessaging::{
            GW_HWNDNEXT, GetClassNameW, GetForegroundWindow, GetTopWindow, GetWindow,
            GetWindowRect, GetWindowThreadProcessId, HTCAPTION, HWND_NOTOPMOST, HWND_TOPMOST,
            IsWindowVisible, PEN_FLAG_BARREL, PEN_FLAG_ERASER, PEN_FLAG_INVERTED,
            PEN_MASK_PRESSURE, PT_PEN, PT_TOUCH, PostMessageW, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SendMessageW, SetWindowPos, WM_KEYDOWN, WM_KEYUP, WM_NCHITTEST,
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
    v.push(Press(Key::B));
    let text_only = env::var_os("INPUT_TEXT").is_some();
    v.extend(if text_only {
        vec![]
    } else {
        vec![
            Input(Pen(0, 0)),
            Stroke(100),
            Input(Mouse),
            Input(Pen(-100, 0)),
            Input(Pen(200, PEN_FLAG_BARREL)),
            Input(Pen(-200, PEN_FLAG_ERASER | PEN_FLAG_INVERTED)),
        ]
    });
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
                Click("メモを書く"),
                Click("資料の言葉"),
            ],
        ),
        (
            "依頼",
            vec![
                Click("AIに頼む"),
                Check("依頼欄", |d| d.state.compare.ask.open),
                Click("依頼文"),
            ],
        ),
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

fn own(w: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
    pid == std::process::id()
}

fn caption() -> Option<(HWND, POINT)> {
    unsafe {
        let mut w = GetTopWindow(None).ok()?;
        loop {
            if own(w) && IsWindowVisible(w).as_bool() {
                let mut rect = RECT::default();
                let mut origin = POINT::default();
                GetWindowRect(w, &mut rect).ok()?;
                if !ClientToScreen(w, &mut origin).as_bool() {
                    return None;
                }
                let pt = POINT {
                    x: (rect.left + rect.right) / 2,
                    y: (rect.top + origin.y) / 2,
                };
                let packed = LPARAM(((pt.y as isize) << 16) | (pt.x as isize & 0xffff));
                if SendMessageW(w, WM_NCHITTEST, None, Some(packed)).0 == HTCAPTION as isize {
                    return Some((w, pt));
                }
            }
            w = GetWindow(w, GW_HWNDNEXT).ok()?;
        }
    }
}

fn above(w: HWND, on: bool) {
    let place = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let _ = unsafe {
        SetWindowPos(
            w,
            Some(place),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

// マウスを動かさず、題の帯だけを一度押す。
fn tap_caption(w: HWND, pt: POINT) -> Option<Device> {
    unsafe {
        let device = Device(CreateSyntheticPointerDevice(PT_TOUCH, 1, POINTER_FEEDBACK_NONE).ok()?);
        let target = WindowFromPoint(pt);
        if target != w || !own(target) {
            return None;
        }
        for flags in [
            POINTER_FLAG_DOWN | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
            POINTER_FLAG_UP,
        ] {
            let touch = POINTER_TOUCH_INFO {
                pointerInfo: POINTER_INFO {
                    pointerType: PT_TOUCH,
                    pointerId: 1,
                    pointerFlags: flags,
                    ptPixelLocation: pt,
                    ..Default::default()
                },
                ..Default::default()
            };
            let info = POINTER_TYPE_INFO {
                r#type: PT_TOUCH,
                Anonymous: POINTER_TYPE_INFO_0 { touchInfo: touch },
            };
            InjectSyntheticPointerInput(device.0, &[info]).ok()?;
        }
        Some(device)
    }
}

#[derive(Default)]
pub(super) struct Gate {
    waiting: Option<Instant>,
    pub(super) ready: bool,
    pub(super) started: bool,
    attempts: u32,
    tap: Option<Device>,
    above: Option<HWND>,
}

impl Run {
    pub(super) fn input_time(&self, event: &str) {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let line = format!("{ms} ms UTC {event}");
        eprintln!("{line}");
        self.log_input(line);
    }

    pub(super) fn ensure_front(&mut self) -> bool {
        if active_test_window().is_some() {
            if !self.gate.ready {
                self.gate.ready = true;
                self.gate.waiting = None;
                self.gate.attempts = 0;
                self.gate.tap = None;
                if let Some(w) = self.gate.above.take() {
                    above(w, false);
                }
                self.start = Instant::now();
                self.input_time("前に出た");
                fs::write(self.path("step"), "試験窓が前面").unwrap();
            }
            return true;
        }
        self.gate.ready = false;
        if self.gate.waiting.is_none() {
            self.gate.waiting = Some(Instant::now());
            fs::write(self.path("step"), "試験窓が前面になるのを待機中").unwrap();
        }
        let elapsed = self.gate.waiting.unwrap().elapsed();
        if elapsed >= Duration::from_secs(60) {
            let mut name = [0; 256];
            let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut name) };
            let class = String::from_utf16_lossy(&name[..n as usize]);
            panic!("試験窓を前面に出せませんでした。前面の窓の種類 {class}");
        }
        if self.gate.attempts < 3
            && elapsed >= Duration::from_secs(20 * u64::from(self.gate.attempts))
            && let Some((w, pt)) = caption()
        {
            self.gate.attempts += 1;
            // 題の帯がほかの窓に隠れていると押せない。前に出るまで、試験窓だけを一番上に置く。
            above(w, true);
            self.gate.above = Some(w);
            self.gate.tap = tap_caption(w, pt);
            self.input_time(if self.gate.tap.is_some() {
                "題の帯を押した"
            } else {
                "題の帯を押せない"
            });
        }
        false
    }
}

struct Device(HSYNTHETICPOINTERDEVICE);
impl Drop for Device {
    fn drop(&mut self) {
        unsafe { DestroySyntheticPointerDevice(self.0) }
    }
}

#[derive(Default)]
pub(super) struct Probe {
    scale: f32,
    ime: Option<JapaneseInput>,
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

    fn inject(&mut self, pos: Pos2, flags: POINTER_FLAGS, pressure: u32, buttons: u32) -> bool {
        unsafe {
            let Some(w) = active_test_window() else {
                return false;
            };
            let mut origin = POINT::default();
            ClientToScreen(w, &mut origin).ok().unwrap();
            let pt = screen_point(origin, pos, self.scale);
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
            if WindowFromPoint(pt) != w || active_test_window() != Some(w) {
                return false;
            }
            InjectSyntheticPointerInput(self.device.as_ref().unwrap().0, &[info]).unwrap();
            true
        }
    }
}

// egui の倍率には OS の DPI とアプリのズームが両方含まれる。
fn screen_point(origin: POINT, pos: Pos2, scale: f32) -> POINT {
    POINT {
        x: origin.x + (pos.x * scale).round() as i32,
        y: origin.y + (pos.y * scale).round() as i32,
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

fn post(w: HWND, key: VIRTUAL_KEY, scan: usize) {
    for (msg, bits) in [(WM_KEYDOWN, 0), (WM_KEYUP, 0xc0000000usize)] {
        unsafe {
            PostMessageW(
                Some(w),
                msg,
                WPARAM(key.0 as usize),
                LPARAM((bits | scan << 16 | 1) as isize),
            )
            .unwrap()
        }
    }
}

// インストール済みの配列だけをこのスレッドで使う。既定の配列は変更しない。
struct JapaneseInput {
    window: HWND,
    previous: Option<HKL>,
    opened: bool,
}

impl JapaneseInput {
    fn begin(window: HWND) -> Option<Self> {
        unsafe {
            let mut guard = Self {
                window,
                previous: None,
                opened: false,
            };
            if GetKeyboardLayout(0).0 as usize & 0xffff != 0x411 {
                let mut layouts = vec![GetKeyboardLayout(0); GetKeyboardLayoutList(None) as usize];
                let count = GetKeyboardLayoutList(Some(&mut layouts));
                let japanese = layouts
                    .into_iter()
                    .take(count as usize)
                    .find(|layout| layout.0 as usize & 0xffff == 0x411)?;
                if active_test_window() != Some(window) {
                    return None;
                }
                guard.previous =
                    Some(ActivateKeyboardLayout(japanese, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0)).ok()?);
            }
            if active_test_window() != Some(window) {
                return None;
            }
            let im = ImmGetContext(window);
            if im.0.is_null() {
                return None;
            }
            if !ImmGetOpenStatus(im).as_bool() {
                guard.opened = ImmSetOpenStatus(im, true).as_bool();
            }
            let open = ImmGetOpenStatus(im).as_bool();
            let _ = ImmReleaseContext(window, im);
            open.then_some(guard)
        }
    }
}

impl Drop for JapaneseInput {
    fn drop(&mut self) {
        unsafe {
            if self.opened && own(self.window) {
                let im = ImmGetContext(self.window);
                if !im.0.is_null() {
                    let _ = ImmSetOpenStatus(im, false);
                    let _ = ImmReleaseContext(self.window, im);
                }
            }
            if let Some(previous) = self.previous {
                let _ = ActivateKeyboardLayout(previous, ACTIVATE_KEYBOARD_LAYOUT_FLAGS(0));
            }
        }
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
                p.scale = c.pixels_per_point();
                let fast = y == -100;
                let at = |i: usize| center + vec2(i as f32 * 4. - 80., y as f32 * w.zoom);
                let start_x = (-80. / w.zoom).round() as i32;
                // 反転したまま浮かせ、接触中だけ消しゴムのボタンを押す。
                let lifted = buttons & !PEN_FLAG_ERASER;
                if p.device.is_none() {
                    if !ready(d) {
                        return false;
                    }
                    assert!(d.rect.contains(at(0)) && d.rect.contains(at(40)));
                    assert_eq!(width(d, start_x, y), 0, "入力前に線があります y={y}");
                    p.device = Some(Device(unsafe {
                        CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_NONE).unwrap()
                    }));
                    p.native = true;
                    if !p.inject(at(0), POINTER_FLAG_UPDATE | POINTER_FLAG_INRANGE, 0, lifted) {
                        p.device = None;
                        p.native = false;
                    }
                    return false;
                }
                if p.stage == 0 {
                    if p.received == 0 {
                        return false;
                    }
                    assert!(!d.painting, "浮かせたペンで描画が始まりました y={y}");
                    assert_eq!(width(d, start_x, y), 0, "浮かせた位置に線があります y={y}");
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
                        if !p.inject(
                            at(i),
                            phase | POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT,
                            if (13..28).contains(&i) { 1024 } else { 256 },
                            buttons,
                        ) {
                            return false;
                        }
                        p.sent += 1;
                    }
                    return false;
                }
                if p.stage == 1 {
                    if !fast && p.received < p.sent {
                        return false;
                    }
                    if !p.inject(at(40), POINTER_FLAG_UP, 0, lifted) {
                        return false;
                    }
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
                let Some(hwnd) = active_test_window() else {
                    return false;
                };
                CHECKING_IME.set(true);
                if !p.tried {
                    p.tried = true;
                    p.ime = JapaneseInput::begin(hwnd);
                    if active_test_window() != Some(hwnd) {
                        p.ime = None;
                        p.tried = false;
                        return false;
                    }
                    if p.ime.is_some() {
                        p.native = true;
                        post(hwnd, VK_A, 0x1e);
                        return false;
                    }
                }
                if p.native {
                    if p.preedit && p.stage == 0 {
                        post(hwnd, VK_RETURN, 0x1c);
                        p.stage = 1;
                        return false;
                    }
                    if !p.committed && self.start.elapsed() < Duration::from_secs(3) {
                        return false;
                    }
                    assert!(!p.preedit || p.committed, "IMEの確定が届きません");
                    p.ime = None;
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
                    // 変換中のEscapeと矢印は、Windowsではアプリに届かない。送ると欄や変換範囲から外れる。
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
                let noted = label == "資料の言葉";
                if noted {
                    let mut notes = d.editor.project().items(theo_core::Kind::Note);
                    assert!(notes.any(|n| {
                        n.values
                            .values()
                            .any(|v| v == &theo_core::Value::Text("空".into()))
                    }));
                }
                assert_eq!(
                    p.tool,
                    Some((
                        d.state.drawing.mode,
                        w.brush.erase,
                        d.state.playing,
                        d.revision - u64::from(noted)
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

#[cfg(test)]
#[test]
fn pen_hits_canvas_on_scaled_monitor_left_of_primary() {
    let pt = screen_point(POINT { x: -1600, y: -120 }, Pos2::new(200., 100.), 1.5);
    assert_eq!((pt.x, pt.y), (-1300, 30));
}
