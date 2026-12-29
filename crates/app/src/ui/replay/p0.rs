use super::*;

fn initial_tabs(d: &Doc) -> bool {
    use doc::Tab::{Canvas, Layers, Settings, Tools};
    let tabs = [
        Canvas,
        Tools,
        Settings,
        Layers,
        crate::ui::references::tab(),
    ];
    d.dock.iter_all_tabs().count() == tabs.len()
        && tabs.iter().all(|t| d.dock.find_tab(t).is_some())
}

fn landscape(steps: &mut Vec<Step>) {
    fn brush(s: &mut Vec<Step>, rgb: &'static str, size: &'static str) {
        s.extend([
            Click("hex"),
            Press(Key::A),
            Text(rgb),
            Press(Key::Enter),
            Color(rgb),
            Click("diameter"),
            Press(Key::A),
            Text(size),
            Press(Key::Enter),
            Diameter(size),
        ]);
    }
    fn name(s: &mut Vec<Step>, text: &'static str) {
        s.extend([
            Double("row"),
            Focus,
            Press(Key::A),
            Text(text),
            Press(Key::Enter),
            Named(text),
        ]);
    }
    fn path(s: &mut Vec<Step>, pts: &[(i32, i32)]) {
        for pair in pts.windows(2) {
            s.push(Line(pair[0], pair[1]));
        }
    }
    brush(steps, "536493", "500");
    steps.push(Line((-950, -335), (950, -335)));
    brush(steps, "A683A2", "420");
    steps.push(Line((-950, -120), (950, -160)));
    brush(steps, "F49676", "420");
    steps.push(Line((-950, -40), (950, -20)));
    brush(steps, "FFCE8A", "290");
    steps.push(Line((-950, 55), (950, 40)));
    brush(steps, "FFF2BC", "250");
    steps.push(Line((320, -174), (320, -174)));
    brush(steps, "FFE0AA", "14");
    steps.extend([
        Line((-740, -250), (-330, -250)),
        Line((-610, -275), (-445, -275)),
        Line((590, -335), (770, -335)),
        Line((460, -200), (710, -200)),
    ]);
    steps.push(Click("row1"));
    steps.push(Check("front", |d| d.selected_index() == 1));
    name(steps, "山");
    steps.extend([
        Press(Key::E),
        Click("diameter"),
        Press(Key::A),
        Text("180"),
        Press(Key::Enter),
        Diameter("180"),
        Line((-390, -250), (390, -250)),
        Press(Key::B),
    ]);
    brush(steps, "786483", "320");
    path(
        steps,
        &[
            (-940, 85),
            (-560, -45),
            (-120, 125),
            (75, 65),
            (380, 190),
            (760, -22),
            (940, 60),
        ],
    );
    brush(steps, "364663", "380");
    path(
        steps,
        &[
            (-950, -20),
            (-725, 10),
            (-380, 155),
            (-120, 230),
            (260, 285),
            (700, 145),
            (950, 18),
        ],
    );
    brush(steps, "19384B", "200");
    path(
        steps,
        &[(-945, 35), (-640, 136), (-185, 232), (600, 210), (945, 68)],
    );
    steps.extend([
        Click("layer-add-menu"),
        Click("add"),
        Check("water", |d| d.editor.project().layers().len() == 3),
    ]);
    name(steps, "湖");
    brush(steps, "387487", "500");
    steps.push(Line((-950, 338), (950, 338)));
    brush(steps, "22546A", "280");
    steps.push(Line((-950, 476), (950, 465)));
    brush(steps, "123546", "160");
    steps.push(Line((-950, 526), (950, 535)));
    brush(steps, "65A4A6", "12");
    for (x, y, length) in [
        (-810, 155, 440),
        (-585, 180, 128),
        (-180, 203, 280),
        (510, 152, 335),
        (645, 280, 190),
        (-380, 385, 290),
        (-250, 410, 165),
        (425, 418, 240),
        (-700, 250, 475),
        (566, 300, 55),
    ] {
        steps.push(Line((x, y), (x + length, y)));
    }
    steps.extend([
        Click("layer-add-menu"),
        Click("add"),
        Check("light", |d| d.editor.project().layers().len() == 4),
    ]);
    name(steps, "光");
    brush(steps, "FFBA74", "23");
    for (x, y, w) in [
        (198, 107, 242),
        (168, 145, 286),
        (246, 181, 124),
        (201, 222, 230),
        (284, 265, 106),
        (213, 305, 160),
        (292, 362, 61),
        (262, 413, 97),
    ] {
        steps.push(Line((x, y), (x + w, y)));
    }
    brush(steps, "FFF2BB", "10");
    for (x, y, w) in [
        (225, 108, 170),
        (298, 132, 110),
        (217, 171, 160),
        (253, 212, 108),
        (274, 253, 60),
        (311, 287, 51),
        (277, 342, 44),
    ] {
        steps.push(Line((x, y), (x + w, y)));
    }
    brush(steps, "102F3C", "120");
    path(steps, &[(-940, 287), (-705, 350), (-534, 433), (-210, 522)]);
    brush(steps, "102F3C", "20");
    for (x, y, h) in [
        (-860, 340, 520),
        (-740, 366, 400),
        (-620, 405, 290),
        (-508, 449, 190),
    ] {
        steps.push(Line((x, y), (x, y - h)));
        for i in 1..=7 {
            let yy = y - h + i * h / 10;
            let radius = i * h / 40;
            path(
                steps,
                &[
                    (x - radius, yy + h / 10),
                    (x, yy),
                    (x + radius, yy + h / 10),
                ],
            );
        }
    }
    brush(steps, "182F46", "9");
    for (x, y, w) in [(-380, -316, 43), (-283, -350, 29), (-180, -295, 36)] {
        path(steps, &[(x - w, y - 12), (x, y), (x + w, y - 14)]);
    }
    brush(steps, "FFCF87", "12");
    steps.push(Pick);
    steps.push(Check("pick", |d| {
        d.editor.project().workspace.brush.color == [255, 242, 188]
    }));
}

pub(super) fn steps(phase: &str, mut steps: Vec<Step>) -> Vec<Step> {
    match phase {
        "edit" => steps.extend([
            Shot("home"),
            Scale(150),
            Shot("home-150"),
            Scale(100),
            Click("新しい作品"),
            New,
            Shot("create"),
            Press(Key::Enter),
            Check("作品1", |d| d.editor.project().name == "作品1"),
            Shot("new"),
            Stroke(-300),
            Check("brush", |d| ink(d, -300)),
            Shot("brush"),
            Double("project-title"),
            Text("夕映えの湖"),
            Press(Key::Enter),
            Check("夕映えの湖", |d| {
                d.editor.project().name == "夕映えの湖"
            }),
            Press(Key::CloseBracket),
            Check("larger", |d| {
                d.editor.project().workspace.brush.diameter == 14.
            }),
            Press(Key::OpenBracket),
            Check("smaller", |d| {
                d.editor.project().workspace.brush.diameter == 12.
            }),
            Press(Key::E),
            Check("erase tool", |d| d.editor.project().workspace.brush.erase),
            Stroke(-300),
            Check("erase", |d| !ink(d, -300)),
            Shot("erase"),
            Press(Key::Z),
            Check("undo", |d| ink(d, -300)),
            Shot("undo"),
            Press(Key::Y),
            Check("redo", |d| !ink(d, -300)),
            Shot("redo"),
            Press(Key::B),
            Check("brush tool", |d| !d.editor.project().workspace.brush.erase),
            Stroke(-200),
            Check("base", |d| ink(d, -200)),
            Click("layer-add-menu"),
            Click("add"),
            Check("add", |d| {
                let p = d.editor.project();
                p.layers().len() == 2 && p.workspace.selected == p.layers()[1].id && !ink(d, -200)
            }),
            Stroke(-100),
            Check("layer", |d| ink(d, -100)),
            Shot("layer"),
            Click("eye1"),
            Check("underlay hidden", |d| {
                !d.editor.project().layers()[0].visible && d.selected_index() == 1
            }),
            Stroke(-145),
            Check("line on selected", |d| {
                d.selected_index() == 1 && ink(d, -145)
            }),
            Press(Key::K),
            Text("Undo"),
            Press(Key::Enter),
            Check("alias undo", |d| !ink(d, -145) && ink(d, -100)),
            Click("eye1"),
            Check("underlay shown", |d| d.editor.project().layers()[0].visible),
            Check("before closing tools", initial_tabs),
            Click("tools-tab"),
            Check("closed tools", |d| {
                d.dock.find_tab(&doc::Tab::Tools).is_none()
            }),
            Press(Key::K),
            Text("道具を表示"),
            Press(Key::Enter),
            Check("tools restored", initial_tabs),
            Click("visible"),
            Check("hide", |d| !d.editor.project().layers()[1].visible),
            Shot("hide"),
            Click("visible"),
            Check("show", |d| d.editor.project().layers()[1].visible),
            Reorder,
            Check("down", |d| {
                d.editor.project().layers()[0].id == d.editor.project().workspace.selected
            }),
            Shot("down"),
            Double("row"),
            Focus,
            Press(Key::A),
            Text("空"),
            Press(Key::Enter),
            Check("rename", |d| d.editor.project().layers()[0].name == "空"),
            Shot("rename"),
            Fade,
            Check("fade", |d| d.editor.project().layers()[0].opacity < 140),
            Press(Key::Z),
            Check("single undo", |d| {
                d.editor.project().layers()[0].opacity == 255
                    && d.editor.project().layers()[0].name == "空"
            }),
            Press(Key::S),
            Check("checkpoint", |d| {
                ready(d) && !d.dirty && d.checkpoint.layers()[0].name == "空"
            }),
            Shot("checkpoint"),
            Stroke(0),
            Check("extra", |d| ink(d, 0)),
            Shot("extra"),
            Click("‹ 作品一覧"),
            Home,
            Click("新しい作品"),
            New,
            Text("朝のスケッチ"),
            Click("「朝のスケッチ」を作成"),
            Check("朝のスケッチ", |d| {
                d.editor.project().name == "朝のスケッチ"
            }),
            Stroke(0),
            Check("朝のスケッチ ink", |d| ink(d, 0)),
            Click("hex"),
            Press(Key::A),
            Text("93C5CC"),
            Press(Key::Enter),
            Color("93C5CC"),
            Click("diameter"),
            Press(Key::A),
            Text("500"),
            Press(Key::Enter),
            Diameter("500"),
            Line((-950, -320), (950, -320)),
            Line((-950, 145), (950, 145)),
            Click("hex"),
            Press(Key::A),
            Text("FFDE96"),
            Press(Key::Enter),
            Color("FFDE96"),
            Click("diameter"),
            Press(Key::A),
            Text("285"),
            Press(Key::Enter),
            Diameter("285"),
            Line((-430, -180), (-430, -180)),
            Click("hex"),
            Press(Key::A),
            Text("457085"),
            Press(Key::Enter),
            Color("457085"),
            Click("diameter"),
            Press(Key::A),
            Text("420"),
            Press(Key::Enter),
            Diameter("420"),
            Line((-940, 230), (-170, 365)),
            Line((-170, 365), (570, -80)),
            Line((570, -80), (940, 165)),
            Line((-940, 415), (940, 415)),
            Click("hex"),
            Press(Key::A),
            Text("214758"),
            Press(Key::Enter),
            Color("214758"),
            Line((-940, 100), (-250, 450)),
            Line((-250, 450), (940, 300)),
            Shot("beta"),
            Click("‹ 作品一覧"),
            Home,
            Shot("switch"),
            Click("夕映えの湖"),
            Check("resume", |d| {
                d.editor.project().name == "夕映えの湖" && ink(d, 0) && d.dirty
            }),
            Shot("resume"),
            Press(Key::K),
            Text("保存時の状態に戻す"),
            Press(Key::Enter),
            Check("restore", |d| !ink(d, 0) && ink(d, -100)),
            Shot("restore"),
            Press(Key::Z),
            Check("undo restore", |d| ink(d, 0)),
            Shot("undo-restore"),
            Scale(150),
            Shot("work-150"),
            Scale(100),
            Shot("work-100"),
            Resize,
            Zoom,
            Pan,
            Click("筆の太さ"),
            Check("brush size", |d| {
                d.editor.project().workspace.brush.diameter != 12.
            }),
            Shot("settings"),
            Stroke(100),
            Close,
        ]),
        "saved" => steps.extend([
            Click("夕映えの湖"),
            Compare("edit"),
            Shot("opened"),
            Stroke(200),
            Check("published", |d| ready(d) && ink(d, 200)),
            Shot("published"),
            Kill,
        ]),
        "pending" => steps.extend([
            Click("夕映えの湖"),
            Compare("saved"),
            Shot("recovered"),
            Stroke(300),
            Check("pending", |d| ink(d, 300) && d.waiting()),
            Shot("pending"),
            Kill,
        ]),
        "final" => steps.extend([
            Click("夕映えの湖"),
            Compare("saved"),
            Check("rollback", |d| !ink(d, 300) && ink(d, 200)),
            Shot("rollback"),
            Click("‹ 作品一覧"),
            Home,
            Shot("list"),
            Click("夕映えの湖"),
            Check("list open", |d| d.editor.project().name == "夕映えの湖"),
            Close,
        ]),
        "window" => steps.extend([Shot("home"), Close]),
        _ => panic!(),
    }
    if phase == "edit" {
        let tail = steps.split_off(
            steps
                .iter()
                .rposition(|s| matches!(s, Step::Scale(150)))
                .unwrap(),
        );
        landscape(&mut steps);
        steps.extend(tail);
    }
    steps
}
