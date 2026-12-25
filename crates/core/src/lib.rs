use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
pub mod storage;
pub type Pixel = [u8; 4];
pub const SIDE: u32 = 64;
type Tile = Arc<Vec<Pixel>>;
pub type Tiles = BTreeMap<u64, Tile>;
fn offset(x: u32, y: u32) -> (u64, usize) {
    (
        ((y / SIDE) as u64) << 32 | u64::from(x / SIDE),
        ((y % SIDE) * SIDE + x % SIDE) as usize,
    )
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct Motion {
    last_id: u64,
    keys: Vec<Keyframe>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct Keyframe {
    id: u64,
    target: u64,
    property: String,
    time: KeyTime,
    value: f64,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct KeyTime {
    kind: String,
    seconds: f64,
}
impl Motion {
    fn sort(&mut self) {
        self.keys.sort_by(|a, b| {
            a.target
                .cmp(&b.target)
                .then_with(|| a.time.seconds.total_cmp(&b.time.seconds))
        })
    }
    fn set(
        &mut self,
        target: u64,
        key: Option<u64>,
        seconds: f64,
        value: f64,
    ) -> Result<(), &'static str> {
        if !seconds.is_finite() {
            return Err("時刻を秒数で指定してください。");
        }
        if !(0.0..=255.).contains(&value) {
            return Err("不透明度は0から255の間で指定してください。");
        }
        let existing = self
            .keys
            .iter()
            .find(|k| k.target == target && k.time.seconds == seconds)
            .map(|k| k.id);
        if key.is_some() && existing.is_some() && key != existing {
            return Err("同じ時刻にキーがあります。別の時刻を指定してください。");
        }
        if let Some(id) = key.or(existing) {
            let k = self
                .keys
                .iter_mut()
                .find(|k| k.id == id && k.target == target)
                .ok_or("キーを選び直してください。")?;
            k.time.seconds = seconds;
            k.value = value;
        } else {
            self.last_id = self
                .last_id
                .checked_add(1)
                .ok_or("キーを追加できません。作品を確認してください。")?;
            self.keys.push(Keyframe {
                id: self.last_id,
                target,
                property: "opacity".into(),
                time: KeyTime {
                    kind: "seconds".into(),
                    seconds,
                },
                value,
            });
        }
        self.sort();
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    #[serde(skip)]
    tiles: Tiles,
}
impl Layer {
    fn new(id: u64, name: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            opacity: 255,
            tiles: Tiles::new(),
        }
    }
    pub fn pixel(&self, x: u32, y: u32) -> Pixel {
        let (k, i) = offset(x, y);
        self.tiles.get(&k).map_or([0; 4], |t| t[i])
    }
    pub fn tiles(&self) -> &Tiles {
        &self.tiles
    }
    pub fn rgba(&self, width: u32, height: u32) -> Vec<u8> {
        let mut out = vec![0; width as usize * height as usize * 4];
        for (&k, tile) in &self.tiles {
            let x = (k as u32) * SIDE;
            let y = ((k >> 32) as u32) * SIDE;
            if x >= width || y >= height {
                continue;
            }
            for j in 0..SIDE.min(height - y) {
                let start = ((y + j) as usize * width as usize + x as usize) * 4;
                let n = SIDE.min(width - x) as usize;
                out[start..start + n * 4]
                    .copy_from_slice(tile[j as usize * 64..][..n].as_flattened());
            }
        }
        out
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Brush {
    pub color: [u8; 3],
    pub diameter: f32,
    pub opacity: u8,
    pub erase: bool,
}
impl Default for Brush {
    fn default() -> Self {
        Self {
            color: [0; 3],
            diameter: 12.,
            opacity: 255,
            erase: false,
        }
    }
}
fn one() -> u32 {
    1
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Workspace {
    #[serde(default = "one")]
    pub version: u32,
    pub selected: u64,
    pub brush: Brush,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<[u8; 3]>,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub layout: serde_json::Value,
    pub time: f64,
}
impl Workspace {
    fn new(selected: u64) -> Self {
        Self {
            version: 1,
            selected,
            brush: Brush::default(),
            colors: Vec::new(),
            zoom: 1.,
            pan: [0.; 2],
            layout: serde_json::Value::Null,
            time: 0.,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Project {
    #[serde(default)]
    pub white: bool,
    pub name: String,
    width: u32,
    height: u32,
    next: u64,
    layers: Vec<Layer>,
    #[serde(skip)]
    motion: Motion,
    #[serde(skip, default = "initial")]
    pub workspace: Workspace,
}
fn initial() -> Workspace {
    Workspace::new(1)
}
impl Project {
    pub fn new(name: String, width: u32, height: u32) -> Result<Self, &'static str> {
        if name.trim().is_empty()
            || width == 0
            || height == 0
            || width.checked_mul(height).is_none()
        {
            return Err("作品名を入力し、幅と高さを1以上にしてください。");
        }
        Ok(Self {
            name,
            width,
            height,
            white: false,
            next: 2,
            layers: vec![Layer::new(1, "レイヤー1".into())],
            motion: Motion::default(),
            workspace: initial(),
        })
    }
    pub fn preview_opacity(&self, opacity: u8) -> Self {
        let mut p = self.clone();
        if let Some(l) = p
            .layers
            .iter_mut()
            .find(|l| l.id == self.workspace.selected)
        {
            l.opacity = opacity;
        }
        p
    }
    pub fn same_art(&self, other: &Self) -> bool {
        self.layers == other.layers
            && self.motion == other.motion
            && self.white == other.white
            && self.size() == other.size()
    }
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }
    // Match blend.hlsl source-over, including its rounding after each layer.
    pub fn sample(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let mut dst = if self.white { [255u32; 4] } else { [0; 4] };
        for l in self.layers.iter().filter(|l| l.visible) {
            let src = l.pixel(x, y);
            let a = u32::from(src[3]) * u32::from(self.opacity(l, self.workspace.time));
            if a == 0 {
                continue;
            }
            let back = dst[3] * (65025 - a);
            let total = a * 255 + back;
            for i in 0..3 {
                dst[i] = (u32::from(src[i]) * a * 255 + dst[i] * back + total / 2) / total;
            }
            dst[3] = (total + 32512) / 65025;
        }
        (dst[3] != 0).then_some([dst[0] as u8, dst[1] as u8, dst[2] as u8])
    }
    pub fn opacity(&self, l: &Layer, time: f64) -> u8 {
        self.value(l.id, "opacity", time)
            .unwrap_or(f64::from(l.opacity))
            .round() as u8
    }
    pub fn value(&self, target: u64, property: &str, time: f64) -> Option<f64> {
        if property != "opacity" || !time.is_finite() {
            return None;
        }
        let base = self.layers.iter().find(|l| l.id == target)?.opacity;
        let mut prev: Option<&Keyframe> = None;
        for k in self
            .motion
            .keys
            .iter()
            .filter(|k| k.target == target && k.property == property)
        {
            if time <= k.time.seconds {
                let Some(a) = prev else { return Some(k.value) };
                if time == k.time.seconds {
                    return Some(k.value);
                }
                return Some(
                    a.value
                        + (k.value - a.value)
                            * ((time - a.time.seconds) / (k.time.seconds - a.time.seconds)),
                );
            }
            prev = Some(k)
        }
        Some(prev.map_or(f64::from(base), |k| k.value))
    }
}
pub enum Edit {
    Add(String),
    Rename(String),
    Visible(bool),
    Move(usize),
    Delete,
    Opacity(u8),
    Key(f64, f64),
    ChangeKey(u64, f64, f64),
}
struct Stroke {
    layer: usize,
    brush: Brush,
    last: [f32; 2],
    pressure: f32,
    before: Tiles,
    coverage: BTreeMap<u64, Vec<u8>>,
}
enum Change {
    Restore(Box<Project>),
    Paint(usize, Tiles),
    Layers(Vec<Layer>, Motion, u64),
}
pub struct Editor {
    project: Project,
    active: Option<Stroke>,
    undo: Vec<Change>,
    redo: Vec<Change>,
}
impl Editor {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            active: None,
            undo: vec![],
            redo: vec![],
        }
    }
    pub fn rename_project(&mut self, name: String) {
        self.project.name = name;
        for change in self.undo.iter_mut().chain(&mut self.redo) {
            if let Change::Restore(p) = change {
                p.name.clone_from(&self.project.name);
            }
        }
    }
    pub fn project(&self) -> &Project {
        &self.project
    }
    pub fn workspace(&mut self) -> &mut Workspace {
        &mut self.project.workspace
    }
    fn selected(&self) -> Result<usize, &'static str> {
        if self.active.is_some() {
            return Err("描き終えてからレイヤーを変更してください。");
        }
        self.project
            .layers
            .iter()
            .position(|l| l.id == self.project.workspace.selected)
            .ok_or("レイヤー一覧から描く先を選んでください。")
    }
    pub fn toggle_visibility(&mut self, id: u64) -> Result<(), &'static str> {
        self.selected()?;
        let p = &mut self.project;
        let i = p
            .layers
            .iter()
            .position(|l| l.id == id)
            .ok_or("レイヤー一覧から描く先を選んでください。")?;
        self.undo.push(Change::Layers(
            p.layers.clone(),
            p.motion.clone(),
            p.workspace.selected,
        ));
        p.layers[i].visible = !p.layers[i].visible;
        self.redo.clear();
        Ok(())
    }
    pub fn edit(&mut self, edit: Edit) -> Result<(), &'static str> {
        let i = self.selected()?;
        let p = &mut self.project;
        let id = p.layers[i].id;
        let layer = &p.layers[i];
        if match &edit {
            Edit::Visible(v) => *v == layer.visible,
            Edit::Move(j) => *j == i,
            Edit::Opacity(v) => *v == layer.opacity,
            Edit::Rename(name) => *name == layer.name,
            _ => false,
        } {
            return Ok(());
        }
        let old = Change::Layers(p.layers.clone(), p.motion.clone(), id);
        match edit {
            Edit::Add(name) => {
                p.layers.insert(i + 1, Layer::new(p.next, name));
                p.workspace.selected = p.next;
                p.next += 1;
            }
            Edit::Rename(s) => p.layers[i].name = s,
            Edit::Visible(v) => p.layers[i].visible = v,
            Edit::Move(j) => {
                if j >= p.layers.len() {
                    return Err("レイヤーの移動先を選び直してください。");
                }
                let l = p.layers.remove(i);
                p.layers.insert(j, l);
            }
            Edit::Delete => {
                if p.layers.len() == 1 {
                    return Err("最後のレイヤーは削除できません。");
                }
                p.layers.remove(i);
                p.motion.keys.retain(|k| k.target != id);
                p.workspace.selected = p.layers[i.min(p.layers.len() - 1)].id;
            }
            Edit::Opacity(v) => p.layers[i].opacity = v,
            Edit::Key(t, v) => p.motion.set(id, None, t, v)?,
            Edit::ChangeKey(key, t, v) => p.motion.set(id, Some(key), t, v)?,
        }
        self.undo.push(old);
        self.redo.clear();
        Ok(())
    }
    pub fn begin(&mut self, at: [f32; 2]) -> Result<(), &'static str> {
        self.begin_pressure(at, None)
    }
    pub fn begin_pressure(
        &mut self,
        at: [f32; 2],
        pressure: Option<f32>,
    ) -> Result<(), &'static str> {
        let layer = self.selected()?;
        if !self.project.layers[layer].visible {
            return Err("非表示のレイヤーです。表示してから描いてください。");
        }
        let brush = self.project.workspace.brush.clone();
        if !brush.diameter.is_finite() || brush.diameter <= 0. || !at.iter().all(|v| v.is_finite())
        {
            return Err("ブラシの太さか描画位置を確認してください。");
        }
        self.active = Some(Stroke {
            layer,
            brush,
            last: at,
            pressure: force(pressure),
            before: Tiles::new(),
            coverage: BTreeMap::new(),
        });
        self.line_pressure(at, pressure)
    }
    pub fn line(&mut self, to: [f32; 2]) -> Result<(), &'static str> {
        self.line_pressure(to, None)
    }
    pub fn line_pressure(
        &mut self,
        to: [f32; 2],
        pressure: Option<f32>,
    ) -> Result<(), &'static str> {
        let s = self
            .active
            .as_mut()
            .ok_or("線が途切れました。もう一度描き始めてください。")?;
        if !to.iter().all(|v| v.is_finite()) {
            return Err("ペンの位置を読み取れません。もう一度描いてください。");
        }
        let [a, b] = s.last;
        s.last = to;
        let [x, y] = to;
        let dx = x - a;
        let dy = y - b;
        let prev = s.pressure;
        s.pressure = force(pressure);
        let r = s.brush.diameter * 0.5 * prev.max(s.pressure) + 0.5;
        let p = &mut self.project;
        let tiles = &mut p.layers[s.layer].tiles;
        // 線分からの距離で塗り、一筆の中では被覆率の最大値だけを使う。
        for j in (b.min(y) - r) as u32..((b.max(y) + r).ceil() as u32).min(p.height) {
            // この走査行から筆半径以内の線分だけを調べる。
            let (left, right) = if dy.abs() < f32::EPSILON {
                (a.min(x), a.max(x))
            } else {
                let near = |v: f32| a + dx * ((j as f32 + 0.5 - b + v) / dy).clamp(0., 1.);
                let (lo, hi) = (near(-r), near(r));
                (lo.min(hi), lo.max(hi))
            };
            for i in (left - r) as u32..((right + r).ceil() as u32).min(p.width) {
                let u = i as f32 + 0.5 - a;
                let v = j as f32 + 0.5 - b;
                let t =
                    ((u * dx + v * dy) / (dx * dx + dy * dy).max(f32::MIN_POSITIVE)).clamp(0., 1.);
                let radius = 0.5 + s.brush.diameter * 0.5 * (prev + (s.pressure - prev) * t);
                let alpha = ((radius - ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt())
                    .clamp(0., 1.)
                    * s.brush.opacity as f32)
                    .round() as u8;
                if alpha == 0 {
                    continue;
                }
                let (k, n) = offset(i, j);
                let cover = s.coverage.entry(k).or_insert_with(|| vec![0; 4096]);
                if alpha <= cover[n] {
                    continue;
                }
                cover[n] = alpha;
                let original = s
                    .before
                    .get(&k)
                    .or_else(|| tiles.get(&k))
                    .map_or([0; 4], |t| t[n]);
                let pixel = paint(original, &s.brush, alpha);
                if tiles.get(&k).map_or([0; 4], |t| t[n]) == pixel {
                    continue;
                }
                let tile = tiles
                    .entry(k)
                    .or_insert_with(|| Arc::new(vec![[0; 4]; 4096]));
                s.before.entry(k).or_insert_with(|| tile.clone());
                Arc::make_mut(tile)[n] = pixel;
            }
        }
        Ok(())
    }
    pub fn finish(&mut self, cancel: bool) -> usize {
        let Some(s) = self.active.take() else {
            return 0;
        };
        let count = s.before.len();
        if count > 0 {
            let mut change = Change::Paint(s.layer, s.before);
            if cancel {
                self.swap(&mut change)
            } else {
                if !s.brush.erase {
                    let colors = &mut self.project.workspace.colors;
                    colors.retain(|c| *c != s.brush.color);
                    colors.insert(0, s.brush.color);
                    colors.truncate(6);
                }
                self.undo.push(change);
                self.redo.clear()
            }
        }
        count
    }
    fn swap(&mut self, c: &mut Change) {
        let p = &mut self.project;
        match c {
            Change::Restore(old) => std::mem::swap(p, old.as_mut()),
            Change::Paint(i, tiles) => {
                for (k, t) in tiles {
                    {
                        let tiles = &mut p.layers[*i].tiles;
                        let prior = tiles
                            .remove(k)
                            .unwrap_or_else(|| Arc::new(vec![[0; 4]; 4096]));
                        if t.iter().any(|p| *p != [0; 4]) {
                            tiles.insert(*k, t.clone());
                        }
                        *t = prior;
                    }
                }
            }
            Change::Layers(l, m, id) => {
                std::mem::swap(&mut p.layers, l);
                std::mem::swap(&mut p.motion, m);
                std::mem::swap(&mut p.workspace.selected, id)
            }
        }
    }
    pub fn restore(&mut self, saved: Project) {
        self.finish(false);
        self.undo.push(Change::Restore(Box::new(std::mem::replace(
            &mut self.project,
            saved,
        ))));
        self.redo.clear();
    }
    pub fn before_restore(&self) -> Option<&Project> {
        match self.undo.last() {
            Some(Change::Restore(p)) => Some(p),
            _ => None,
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() && self.active.is_none()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.active.is_none()
    }
    pub fn undo(&mut self) {
        if self.active.is_none()
            && let Some(mut c) = self.undo.pop()
        {
            self.swap(&mut c);
            self.redo.push(c)
        }
    }
    pub fn redo(&mut self) {
        if self.active.is_none()
            && let Some(mut c) = self.redo.pop()
        {
            self.swap(&mut c);
            self.undo.push(c)
        }
    }
}
fn paint(mut dst: Pixel, b: &Brush, alpha: u8) -> Pixel {
    let a = u32::from(alpha);
    let back = u32::from(dst[3]) * (255 - a);
    if b.erase {
        dst[3] = ((back + 127) / 255) as u8;
        if dst[3] == 0 {
            return [0; 4];
        }
        return dst;
    }
    let sum = a * 255 + back;
    for (v, c) in dst.iter_mut().zip(b.color) {
        *v = ((u32::from(c) * a * 255 + u32::from(*v) * back + sum / 2) / sum) as u8
    }
    dst[3] = ((sum + 127) / 255) as u8;
    dst
}
#[cfg(test)]
mod tests;

fn force(p: Option<f32>) -> f32 {
    p.filter(|v| v.is_finite()).unwrap_or(1.).clamp(0., 1.)
}
