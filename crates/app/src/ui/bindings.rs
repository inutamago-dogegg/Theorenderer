use super::*;
use theocore::keys::{self, Action, Chord, GLOBAL, Keys, Platform, Press};

fn action(id: &str, name: &str, defaults: &str, scopes: &str) -> Action {
    let mut a = keys::common(id).unwrap_or_else(|| Action {
        id: id.into(),
        name: name.into(),
        words: vec![],
        keys: defaults
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect(),
        scopes: vec![],
    });
    a.scopes = scopes.split_whitespace().map(String::from).collect();
    a
}

pub(super) fn table(reg: &Registry) -> keys::Table {
    let mut actions = vec![
        action("new", "", "", ""),
        action("commands", "", "", ""),
        action("save", "", "", ""),
        action("undo", "", "", ""),
        action("redo", "", "", ""),
        action("fit", "", "", ""),
        action("solo", "作品だけを表示", "Tab", ""),
        action("smaller", "筆を細くする", "[", ""),
        action("larger", "筆を太くする", "]", ""),
        action("confirm-warp", "変形を決定", "Enter Shift+Enter", "warp"),
        action(
            "close-polygon",
            "多角形を閉じる",
            "Enter Shift+Enter",
            "polygon",
        ),
        action("finish-text", "文字を確定", "Mod+Enter", "lettering"),
        action("move", "移動", "W", "canvas scene"),
        action("rotate", "回転", "E", "scene"),
        action("scale", "倍率", "R", "scene"),
        action("group", "グループにする", "Mod+G", "scene"),
        action("ungroup", "グループを解除", "Mod+Shift+G", "scene"),
        action("focus-object", "選んだ物に近づく", "F", "side"),
        action("graph-fit", "計算の全体を見る", "F Home", "graph"),
        action("graph-add", "計算を追加", "Shift+A", "graph"),
        action("copy", "", "", "graph points"),
        action("paste", "", "", ""),
        action("duplicate", "", "", "graph scene"),
        action("delete", "", "", "graph scene points"),
        action("play", "", "", "time"),
        action("song-play", "曲を再生・一時停止", "Space", "song"),
        action("song-in", "曲の始まり", "I", "song"),
        action("song-out", "曲の終わり", "O", "song"),
        action("song-left", "つまみを左へ", "Left", "song"),
        action("song-right", "つまみを右へ", "Right", "song"),
        action(
            "song-left-large",
            "つまみを大きく左へ",
            "Shift+Left",
            "song",
        ),
        action(
            "song-right-large",
            "つまみを大きく右へ",
            "Shift+Right",
            "song",
        ),
        action("previous-key", "前のキー", "J", "timeline"),
        action("next-key", "次のキー", "K", "time"),
        action("start", "初め", "Home", "time"),
        action("end", "終わり", "End", "time"),
        action("previous-frame", "前のコマ", "Left", "time"),
        action("next-frame", "次のコマ", "Right", "time"),
        action("ease", "緩急", "F9", "points"),
        action("small", "小さく", "N", ""),
        action("gray", "白黒", "G", ""),
        action("mirror", "左右逆", "M", ""),
        action("blur", "ぼかす", "J", "review"),
    ];
    for t in &reg.tools {
        let mut a = action(
            t.id,
            t.name,
            if matches!(t.id, "fill" | "gradient") {
                ""
            } else {
                t.key.name()
            },
            if matches!(t.id, "eraser" | "長方形") {
                "canvas nodes"
            } else {
                "canvas nodes scene"
            },
        );
        a.words = t.aliases.split_whitespace().map(String::from).collect();
        actions.push(a);
    }
    for c in &reg.commands {
        let mut a = action(c.id, c.name, "", c.screen.unwrap_or(""));
        if let Some(k) = c.key {
            a.keys
                .push(chord(k.logical_key, None, k.modifiers).unwrap());
        }
        actions.push(a);
    }
    keys::Table {
        actions,
        overlays: vec!["graph".into(), "lettering".into()],
    }
}

fn chord(k: Key, physical: Option<Key>, m: Modifiers) -> Option<Chord> {
    let p = Platform::current();
    let name = k.name();
    let key = if name.len() > 1 && k.symbol_or_name().len() == 1 {
        k.symbol_or_name()
    } else {
        name
    };
    let pos = physical.unwrap_or(k).name();
    let code = if pos.len() == 1 && pos.as_bytes()[0].is_ascii_digit() {
        format!("Digit{pos}")
    } else if pos.len() == 1 && pos.as_bytes()[0].is_ascii_alphabetic() {
        format!("Key{pos}")
    } else {
        String::new()
    };
    Press {
        key: key.into(),
        code,
        ctrl: m.ctrl || (p != Platform::Mac && m.command),
        meta: m.mac_cmd || (p == Platform::Mac && m.command),
        shift: m.shift,
        alt: m.alt,
        composing: false,
    }
    .chord(p)
}

pub(super) struct Bindings {
    keys: Keys,
    focused: bool,
    labels: Arc<std::collections::HashMap<String, String>>,
    pub(super) edit: Option<KeyEdit>,
    pub(super) pinned: Option<String>,
    pub(super) reselect: bool,
}

pub(super) struct KeyEdit {
    pub id: String,
    pub error: Option<keys::Error>,
}
impl Bindings {
    pub(super) fn new(config: &std::path::Path) -> Self {
        let place = if cfg!(test) {
            config.join("Theo")
        } else {
            env::var_os("THEORENDERER_KEYS")
                .map(PathBuf::from)
                .or_else(|| env::var_os("THEORENDERER_CONFIG").map(|_| config.join("Theo")))
                .or_else(keys::place)
                .unwrap_or_else(|| config.join("Theo"))
        };
        let keys = Keys::open(&place, "theorenderer", table(&REG)).unwrap();
        let mut this = Self {
            keys,
            focused: false,
            labels: Arc::default(),
            edit: None,
            pinned: None,
            reselect: false,
        };
        this.rebuild();
        this
    }
    fn rebuild(&mut self) {
        let mut labels = std::collections::HashMap::<String, String>::new();
        for row in self.keys.all() {
            let label = row
                .keys
                .iter()
                .map(|k| k.label.as_str())
                .collect::<Vec<_>>()
                .join(" / ");
            labels.insert(row.id.clone(), label);
        }
        self.labels = Arc::new(labels);
    }
    pub(super) fn refresh_focus(&mut self, focused: bool) {
        if focused && !self.focused && self.keys.refresh() {
            self.rebuild()
        }
        self.focused = focused;
    }
    pub(super) fn begin(&mut self, ctx: &Context) {
        self.refresh_focus(ctx.input(|i| i.focused));
        ctx.data_mut(|d| d.insert_temp(Id::unique("key-labels"), self.labels.clone()));
    }
    pub(super) fn rows(&self) -> &[keys::Row] {
        self.keys.all()
    }
    pub(super) fn waiting(&self) -> bool {
        self.edit.is_some()
    }
    pub(super) fn listen(&mut self, id: String) {
        self.edit = Some(KeyEdit { id, error: None });
    }
    pub(super) fn change(&mut self, ctx: &Context, key: Option<Chord>, replace: keys::Replace) {
        let Some(edit) = &mut self.edit else { return };
        let result = match key {
            Some(key) => self.keys.assign(&edit.id, vec![key], replace),
            None => self.keys.reset(&edit.id),
        };
        if let Err(error) = result {
            edit.error = Some(error);
        } else {
            self.pinned = Some(edit.id.clone());
            self.reselect = true;
            self.edit = None;
            self.rebuild();
            self.begin(ctx);
        }
        ctx.request_repaint();
    }
    pub(super) fn capture(&mut self, ctx: &Context, composing: bool) {
        // egui は入力の配布前に Tab と矢印の移動先を決める。
        ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
        let event = ctx.input_mut(|i| {
            let mut first = None;
            i.events.retain(|e| {
                match e {
                    Event::Key {
                        pressed: true,
                        repeat: false,
                        ..
                    }
                    | Event::Copy
                    | Event::Cut
                    | Event::Paste(_)
                    | Event::PasteImage(_) => {
                        if first.is_none() && !composing {
                            first = Some(e.clone());
                        }
                    }
                    Event::Key { .. } | Event::Text(_) | Event::Ime(_) => (),
                    _ => return true,
                }
                false
            });
            first
        });
        let Some(event) = event else { return };
        let edit = self.edit.as_mut().unwrap();
        if let Event::Key {
            key,
            physical_key,
            modifiers,
            ..
        } = event
        {
            if key == Key::Escape {
                self.edit = None;
                return;
            }
            if key == Key::Enter
                && !modifiers.any()
                && let Some(keys::Error::Taken { key, .. }) = &edit.error
            {
                let key = key.clone();
                self.change(ctx, Some(key), keys::Replace::Take);
                return;
            }
            if let Some(key) = chord(key, physical_key, modifiers) {
                self.change(ctx, Some(key), keys::Replace::Ask);
                return;
            }
        }
        edit.error = Some(keys::Error::Unknown);
    }
    // 手前の場面で別の操作になるキーだけを一覧から外す。
    pub(super) fn active_label(&self, id: &str, scopes: &[&str]) -> String {
        self.rows()
            .iter()
            .filter(|row| row.id == id)
            .flat_map(|row| &row.keys)
            .filter(|k| self.keys.find(&k.key, scopes, keys::Focus::Open) == Some(id))
            .map(|k| k.label.as_str())
            .collect::<Vec<_>>()
            .join(" / ")
    }
    // 作品の割り当てを変えても、文字欄はOS標準の編集キーを受け取る。
    pub(super) fn editing_clipboard(event: &Event) -> Option<&'static str> {
        let Event::Key {
            key,
            physical_key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if !modifiers.command && !modifiers.ctrl && !modifiers.mac_cmd {
            return None;
        }
        let key = chord(*key, *physical_key, *modifiers)?;
        ["copy", "cut", "paste"]
            .into_iter()
            .find(|id| keys::common(id).is_some_and(|a| a.keys.contains(&key)))
    }
    pub(super) fn find(
        &self,
        event: &Event,
        scopes: &[&str],
        text: bool,
        control: bool,
    ) -> Option<&str> {
        let Event::Key {
            key,
            physical_key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        let focus = if text {
            keys::Focus::Text
        } else if control {
            keys::Focus::Control
        } else {
            keys::Focus::Open
        };
        let c = chord(*key, *physical_key, *modifiers)?;
        self.keys.find(&c, scopes, focus).filter(|&id| {
            !text
                || !matches!(
                    id,
                    "duplicate" | "delete" | "copy" | "paste" | "undo" | "redo" | "fit"
                )
        })
    }
}
pub(super) fn label(ctx: &Context, id: &str) -> String {
    ctx.data(|d| {
        d.get_temp::<Arc<std::collections::HashMap<String, String>>>(Id::unique("key-labels"))
    })
    .and_then(|labels| labels.get(id).cloned())
    .unwrap_or_default()
}
pub(super) fn hint(ctx: &Context, name: &str, id: &str) -> String {
    let key = label(ctx, id);
    if key.is_empty() {
        name.trim_end().into()
    } else {
        format!("{name}{key}")
    }
}

impl Doc {
    pub(super) fn scopes(&self, ctx: &Context) -> Vec<&'static str> {
        let mut scopes = vec![];
        if self.screen_id() == "references" && self.state.references.song_open() {
            scopes.push("song");
        }
        if self.screen_id() != "references" && self.state.nodes.under_pointer(ctx) {
            scopes.push("graph")
        }
        let motion = &self.state.motion;
        if self.screen_id() != "references" {
            if motion.open {
                if motion.selected_keys() {
                    scopes.push("points")
                }
                if motion.can_paste() {
                    scopes.push("clipboard")
                }
                scopes.push("timeline")
            }
            scopes.push("time");
        }
        if !motion.open {
            scopes.push("review")
        }
        if let Some(scope) = self.region_scope() {
            scopes.push(scope)
        }
        if self.editing_letters() {
            scopes.push("lettering")
        }
        if self.screen_id() == "scene" && self.state.scene.side {
            scopes.push("side")
        }
        scopes.extend([self.screen_id(), GLOBAL]);
        scopes
    }
    pub(super) fn fit_view(&mut self) {
        match self.screen_id() {
            "compare" => self.state.compare.fit(),
            "past" => self.past.fit(),
            "references" => self.state.references.fit(),
            _ => self.fit(),
        }
    }
    pub(super) fn run_key(&mut self, id: &str, graph: Option<Pos2>) {
        if let Some(at) = graph
            && matches!(
                id,
                "graph-add" | "graph-fit" | "copy" | "paste" | "delete" | "duplicate"
            )
        {
            self.state.nodes.action = Some((id.into(), at));
            return;
        }
        if let Some(t) = REG.tools.iter().find(|t| t.id == id) {
            self.activate(t);
            return;
        }
        if let Some(c) = REG.commands.iter().find(|c| c.id == id) {
            (c.run)(self);
            return;
        }
        match id {
            id if id.starts_with("song-") => self.state.references.song_key(id),
            "save" => {
                self.finish_letters();
                self.write(Mode::Save)
            }
            "confirm-warp" | "close-polygon" => self.confirm_region(),
            "finish-text" => self.finish_letters(),
            "undo" | "redo" => self.history(id == "undo"),
            "fit" => self.fit_view(),
            "solo" => self.solo = !self.solo,
            "move" => scene::activate(self, 0),
            "rotate" => self.state.scene.mode = 1,
            "scale" => self.state.scene.mode = 2,
            "group" | "ungroup" => scene::group(self, id == "ungroup"),
            "focus-object" => self.state.scene.focus_selection = true,
            "delete" | "duplicate" if !self.state.motion.selected_keys() || id == "duplicate" => {
                scene::copies(self, id == "delete")
            }
            "smaller" | "larger" => {
                let b = &mut self.editor.workspace().brush;
                let grow = id == "larger";
                let x = b.diameter;
                let below = |limit| x < limit || (!grow && x == limit);
                let step = if below(10.) {
                    1.
                } else if below(30.) {
                    2.
                } else if below(100.) {
                    5.
                } else if below(200.) {
                    10.
                } else {
                    25.
                };
                b.diameter = (x + if grow { step } else { -step }).clamp(1., 500.);
            }
            "small" | "gray" | "mirror" | "blur" => self.state.compare.view.toggle_id(id),
            _ => motion::keyboard(self, id),
        }
    }
}

impl Studio {
    pub(super) fn front_window(&self, ctx: &Context) -> bool {
        self.other_window(ctx) || self.doc.as_ref().is_some_and(|d| d.export.settings_open())
    }
    fn other_window(&self, ctx: &Context) -> bool {
        self.dialog.is_some()
            || self.doc.as_ref().is_some_and(|d| d.outside.open)
            || Popup::is_any_open(ctx)
            || self
                .doc
                .as_ref()
                .is_some_and(|d| d.state.drawing.window_open() || d.state.nodes.searching())
    }
    pub(super) fn route_keys(&mut self, ctx: &Context) {
        let exporting = self.doc.as_ref().is_some_and(|d| d.export.settings_open());
        if self.other_window(ctx) || !ctx.input(|i| i.focused) {
            return;
        }
        if !ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    Event::Key { pressed: true, .. } | Event::Copy | Event::Paste(_)
                )
            })
        }) {
            return;
        }
        let focus = ctx.memory(|m| m.focused());
        let text = focus.is_some_and(|id| egui_text_focused(ctx, id));
        let control = focus.is_some()
            || ctx
                .interaction_snapshot(|s| s.hovered.iter().copied().collect::<Vec<_>>())
                .into_iter()
                .any(|id| {
                    ctx.read_response(id)
                        .is_some_and(|r| r.sense.senses_click() && !r.sense.senses_drag())
                });
        let scopes = self
            .doc
            .as_ref()
            .map_or_else(|| vec![GLOBAL], |d| d.scopes(ctx));
        let graph = ctx
            .input(|i| i.pointer.hover_pos())
            .filter(|_| scopes.contains(&"graph"));
        let actions = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    Event::Key { key, repeat, .. } => Some((
                        self.bindings
                            .find(e, &scopes, text, control && !scopes.contains(&"song"))?
                            .to_owned(),
                        Some((*key, *repeat)),
                    )),
                    Event::Copy if !text => Some(("copy".into(), None)),
                    Event::Paste(_) if !text => Some(("paste".into(), None)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        for (id, press) in actions {
            if id == "compare.discard"
                && (text
                    || matches!(press, Some((_, true)))
                    || scopes.contains(&"points")
                    || scopes.contains(&"graph"))
            {
                continue;
            }
            if id.starts_with("song-") {
                if text {
                    continue;
                }
                if let Some((key, repeat)) = press {
                    ctx.input_mut(|i| {
                        i.events
                            .retain(|e| !matches!(e,Event::Key{key:k,..} if *k==key))
                    });
                    if repeat && matches!(id.as_str(), "song-play" | "song-in" | "song-out") {
                        continue;
                    }
                }
            }
            if exporting
                && (text
                    || ctx.input(|i| i.pointer.primary_down())
                    || !matches!(id.as_str(), "save" | "undo" | "redo"))
            {
                continue;
            }
            // 依頼欄を開いたまま、送る一コマを資料画面で選べるようにする。
            if self.doc.as_ref().is_some_and(|d| d.state.compare.ask.open)
                && !matches!(
                    id.as_str(),
                    "save" | "undo" | "redo" | "references.toggle" | "commands"
                )
            {
                continue;
            }
            match id.as_str() {
                "commands" => {
                    self.graph_commands = graph;
                    self.command.clear();
                    self.dialog = Some(Dialog::Commands);
                    self.focus = true;
                    return;
                }
                "new" => {
                    self.leave(Exit::New);
                    return;
                }
                _ => (),
            }
            let Some(d) = &mut self.doc else { return };
            if matches!(id.as_str(), "small" | "gray" | "mirror" | "blur") {
                if let Some((key, false)) = press {
                    d.state.compare.view.hold(&id, key, ctx)
                }
                continue;
            }
            if id == "copy" && graph.is_none() && !scopes.contains(&"points") {
                continue;
            }
            if id == "paste" && graph.is_none() && !scopes.contains(&"clipboard") {
                continue;
            }
            if id == "solo" && d.solo {
                ctx.memory_mut(|m| m.stop_text_input());
            }
            if d.editing_letters() && matches!(id.as_str(), "save" | "finish-text") {
                if let Some((key, _)) = press {
                    ctx.input_mut(|i| {
                        i.events
                            .retain(|e| !matches!(e,Event::Key{key:k,pressed:true,..} if *k==key))
                    });
                }
                d.letter_action(&id);
            } else {
                d.run_key(&id, graph);
            }
            return;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::root;

    fn press(label: &str) -> Event {
        let mut name = label;
        let mut m = Modifiers::NONE;
        for (prefix, flag) in [
            ("Ctrl+", Modifiers::CTRL),
            ("Alt+", Modifiers::ALT),
            ("Shift+", Modifiers::SHIFT),
            ("⌥", Modifiers::ALT),
            ("⇧", Modifiers::SHIFT),
            ("⌘", Modifiers::COMMAND),
        ] {
            if let Some(rest) = name.strip_prefix(prefix) {
                m |= flag;
                name = rest
            }
        }
        let key = Key::from_name(match name {
            "⌫" => "Backspace",
            "⌦" => "Delete",
            other => other,
        })
        .unwrap();
        Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: m,
        }
    }
    #[test]
    fn printed_bindings_resolve_in_each_scope() {
        let keys = Bindings::new(&root());
        for row in keys.rows() {
            let scopes = if row.scopes.is_empty() {
                vec![GLOBAL]
            } else {
                row.scopes.iter().map(String::as_str).collect()
            };
            for scope in scopes {
                for k in &row.keys {
                    let event = press(&k.label);
                    assert_eq!(
                        keys.find(&event, &[scope, GLOBAL], false, false),
                        Some(row.id.as_str()),
                        "{} {}",
                        row.name,
                        k.label
                    );
                    assert!(
                        keys.labels[row.id.as_str()]
                            .split(" / ")
                            .any(|s| s == k.label)
                    );
                }
            }
        }
    }
    #[test]
    fn editing_and_button_keys() {
        let keys = Bindings::new(&root());
        let scopes = ["graph", "scene", "time", GLOBAL];
        for id in [
            "undo",
            "redo",
            "duplicate",
            "fit",
            "copy",
            "paste",
            "delete",
            "rotate",
            "play",
            "graph-fit",
        ] {
            for key in keys.labels[id].split(" / ") {
                assert_eq!(keys.find(&press(key), &scopes, true, false), None, "{key}");
            }
        }
        for key in ["Backspace", "Shift+Backspace"] {
            assert_eq!(keys.find(&press(key), &scopes, false, true), None);
        }
        assert_eq!(
            keys.find(&press("Delete"), &scopes, false, true),
            Some("delete")
        );
        assert_eq!(
            keys.find(&press("E"), &["canvas"], false, false),
            Some("eraser")
        );
        assert_eq!(
            keys.find(&press("E"), &["scene"], false, false),
            Some("rotate")
        );
        assert_eq!(keys.active_label("start", &scopes), "");
        assert_eq!(keys.active_label("start", &["time", GLOBAL]), "Home");
        assert_eq!(keys.active_label("graph-fit", &scopes), "F / Home");
        assert_eq!(
            keys.find(&press("Home"), &scopes, false, false),
            Some("graph-fit")
        );
        assert_eq!(
            keys.find(&press("Home"), &["time"], false, false),
            Some("start")
        );
        assert_eq!(
            keys.find(&press("J"), &["timeline"], false, false),
            Some("previous-key")
        );
        assert_eq!(
            keys.find(&press("J"), &["review"], false, false),
            Some("blur")
        );
    }
    #[test]
    fn shared_changes_and_broken_settings() {
        let config = root();
        let path = config.join("Theo/keys.json");
        let mut keys = Bindings::new(&config);
        assert!(!path.exists());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path,r#"{"version":1,"common":{"new":["F6"],"save":["F7"],"delete":[]},"tools":{"theorenderer":{"eraser":["F8"]}}}"#).unwrap();
        let ctx = Context::default();
        keys.refresh_focus(true);
        keys.begin(&ctx);
        for (id, key) in [("save", "F7"), ("new", "F6"), ("eraser", "F8")] {
            assert_eq!(label(&ctx, id), key);
            assert_eq!(
                keys.find(&press(key), &["canvas", GLOBAL], false, false),
                Some(id)
            );
        }
        assert_eq!(label(&ctx, "delete"), "");
        assert_eq!(
            keys.find(&press("Backspace"), &["scene"], false, false),
            None
        );
        fs::write(&path, b"{").unwrap();
        keys.refresh_focus(false);
        keys.refresh_focus(true);
        keys.begin(&ctx);
        assert_eq!(
            keys.find(&press("E"), &["canvas"], false, false),
            Some("eraser")
        );
        assert_eq!(
            keys.find(&press("Backspace"), &["scene"], false, false),
            Some("delete")
        );
        assert_eq!(
            label(&ctx, "save"),
            keys::common("save").unwrap().keys[0].label(Platform::current())
        );
    }
}
