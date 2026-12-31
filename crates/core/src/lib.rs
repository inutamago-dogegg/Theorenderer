mod cuts;
pub mod drawing;
pub mod gradient;
pub mod layout;
pub mod motion_mix;
pub mod placement;
pub mod priority;
pub mod psd;
pub mod region;
pub mod sparks;
mod stroke;
pub mod typography;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
pub use stroke::Media;
mod edit;
mod model;
pub mod storage;
use storage::AssetFile;
mod restore;
mod stages;
mod validate;
mod variant;
pub use edit::*;
pub use variant::{Adoption, CONFLICT, Variant};
pub mod eval;
pub mod formula;
pub use eval::{Cache, Frame, Resolved, Source, evaluate};
mod accent;
pub mod fields;
pub mod reel;
mod time;
pub use accent::Accent;
pub use model::*;
pub use time::*;
fn first_stage() -> Id {
    FIRST
}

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
    keys: Arc<Vec<Key>>,
    #[serde(default, flatten)]
    extra: Extra,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Layer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient_area: Option<Arc<region::Region>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timed_pixels: Vec<TimedPixels>,
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    #[serde(default = "first_stage")]
    pub stage: Id,
    #[serde(default)]
    pub content: Content,
    #[serde(default)]
    pub parent: Option<Id>,
    #[serde(default)]
    pub mask: Option<Id>,
    #[serde(default)]
    pub clip: bool,
    #[serde(default)]
    pub protect_alpha: bool,
    #[serde(default)]
    pub fixed: bool,
    #[serde(default)]
    pub blend: Blend,
    #[serde(default)]
    pub values: BTreeMap<String, Value>,
    #[serde(default, flatten)]
    pub extra: Extra,
    #[serde(skip)]
    tiles: Tiles,
    #[serde(skip)]
    pub stage_pixels: Option<Arc<Vec<u8>>>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TimedPixels {
    pub times: [f64; 2],
    pub pixels: Vec<(u32, u32, Pixel)>,
}
impl Project {
    pub fn with_pixels_at(&self, seconds: f64) -> Option<Self> {
        let active = |p: &TimedPixels| p.times[0] <= seconds && seconds < p.times[1];
        if !self
            .layers
            .iter()
            .any(|l| l.timed_pixels.iter().any(active))
        {
            return None;
        }
        let mut frame = self.clone();
        for layer in &mut frame.layers {
            let (width, height) = self.stage_size(layer.stage);
            for patch in layer.timed_pixels.drain(..).filter(|p| active(p)) {
                for (x, y, color) in patch.pixels {
                    if x >= width || y >= height {
                        continue;
                    }
                    let (key, index) = offset(x, y);
                    let tile = layer
                        .tiles
                        .entry(key)
                        .or_insert_with(|| vec![[0; 4]; (SIDE * SIDE) as usize].into());
                    std::sync::Arc::make_mut(tile)[index] = color;
                }
            }
        }
        Some(frame)
    }
}
impl Layer {
    fn new(id: u64, name: String) -> Self {
        Self {
            id,
            name,
            visible: true,
            opacity: 255,
            tiles: Tiles::new(),
            stage_pixels: None,
            timed_pixels: Vec::new(),
            gradient_area: None,
            stage: FIRST,
            content: Content::Raster,
            parent: None,
            mask: None,
            clip: false,
            protect_alpha: false,
            fixed: false,
            blend: Blend::Normal,
            values: BTreeMap::new(),
            extra: Extra::new(),
        }
    }
    pub fn pixel(&self, x: u32, y: u32) -> Pixel {
        let (k, i) = offset(x, y);
        self.tiles.get(&k).map_or([0; 4], |t| t[i])
    }
    pub fn clear_pixels(&mut self) {
        self.tiles.clear()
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
    #[serde(default)]
    pub media: Media,
    pub color: [u8; 3],
    pub diameter: f32,
    pub opacity: u8,
    pub erase: bool,
}
impl Default for Brush {
    fn default() -> Self {
        Self {
            media: Media::default(),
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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) stage_views: BTreeMap<Id, stages::View>,
    #[serde(default = "one")]
    pub version: u32,
    pub selected: u64,
    pub brush: Brush,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub palette: Vec<[u8; 3]>,
    pub zoom: f32,
    pub pan: [f32; 2],
    pub layout: serde_json::Value,
    pub time: f64,
}
impl Workspace {
    fn new(selected: u64) -> Self {
        Self {
            stage_views: Default::default(),
            version: 1,
            selected,
            brush: Brush::default(),
            palette: vec![],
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
    pub project_id: String,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub fps: Option<Time>,
    #[serde(default)]
    pub(crate) issued: BTreeMap<Kind, u64>,
    #[serde(skip)]
    manifest_extra: Extra,
    #[serde(skip)]
    variants: BTreeMap<Id, Arc<Variant>>,
    #[serde(skip)]
    stamp: eval::Stamp,
    #[serde(skip)]
    world: Arc<World>,
    #[serde(default, flatten)]
    pub extra: Extra,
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
    #[cfg(feature = "replay")]
    pub fn brush_scene(width: u32, height: u32, count: usize) -> Self {
        let mut editor = Editor::new(Self::new("波紋".into(), width, height).unwrap());
        for n in 1..count {
            editor.edit(Edit::Add(format!("波紋 {n}"))).unwrap();
        }
        let mut p = editor.project;
        for (i, layer) in p.layers.iter_mut().enumerate() {
            let n = i as u32;
            layer.opacity = 255 - 20 * i as u8;
            layer.blend = [Blend::Normal, Blend::Screen, Blend::Multiply][i % 3];
            for ty in 0..height.div_ceil(SIDE) {
                for tx in 0..width.div_ceil(SIDE) {
                    let mut pixels = vec![[0; 4]; (SIDE * SIDE) as usize];
                    for (j, pixel) in pixels.iter_mut().enumerate() {
                        let x = tx * SIDE + j as u32 % SIDE;
                        let y = ty * SIDE + j as u32 / SIDE;
                        if x < width && y < height {
                            let r = x.abs_diff(width / 3 + n * 47).pow(2)
                                + y.abs_diff(height / 2 + n * 23).pow(2);
                            let band = (r.isqrt() % 96) as u8;
                            if n == 0 || band > 12 {
                                *pixel = [
                                    30 + band,
                                    80 + n as u8 * 12,
                                    210 - band,
                                    if n == 0 { 255 } else { 100 + band },
                                ];
                            }
                        }
                    }
                    layer
                        .tiles
                        .insert((u64::from(ty) << 32) | u64::from(tx), Arc::new(pixels));
                }
            }
        }
        p.workspace.selected = p.layers[count.saturating_sub(4)].id;
        p
    }

    #[cfg(feature = "replay")]
    pub fn masked_brush_scene(width: u32, height: u32) -> Self {
        let mut p = Self::brush_scene(width, height, 8);
        // 上の絵を、筆を入れる層の濃さで切り抜く。
        p.layers[5].clip = true;
        let mask =
            region::Region::make((width, height), |x, _| if x < width / 4 { 255 } else { 0 });
        let ops = mask.mask_ops(&p, 2, false);
        let mut editor = Editor::new(p);
        editor.manual(ops).unwrap();
        editor.project.workspace.selected = editor.project.layers[4].id;
        editor.project
    }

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
            project_id: format!(
                "{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos()
            ),
            manifest_extra: Extra::new(),
            variants: BTreeMap::new(),
            stamp: eval::Stamp::default(),
            revision: 0,
            seed: 0,
            fps: None,
            issued: BTreeMap::from([(Kind::Stage, 1)]),
            world: Arc::default(),
            extra: Extra::new(),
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
            l.values.remove("opacity");
            p.stamp = eval::Stamp::default();
        }
        p
    }
    pub fn same_art(&self, other: &Self) -> bool {
        self.layers == other.layers
            && layout::same(self, other)
            && self.variants == other.variants
            && self.motion == other.motion
            && self.world == other.world
            && self.fps == other.fps
            && self.seed == other.seed
            && self.white == other.white
            && (self.width, self.height) == (other.width, other.height)
    }
    pub fn size(&self) -> (u32, u32) {
        self.stage_size(self.selected_stage())
    }
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }
    pub fn selected_stage(&self) -> Id {
        self.layers
            .iter()
            .find(|l| l.id == self.workspace.selected)
            .map_or(FIRST, |l| l.stage)
    }
    pub fn layer_opacity(&self, f: &Frame, l: &Layer) -> Checked<u8> {
        let mut at = Some(l.uid());
        let mut opacity = 255.;
        while let Some(id) = at {
            if !self.shown_at(self.layer(id)?, f.time.seconds()) {
                return Ok(0);
            }
            if f.values.get(&id.at("visible")).ok_or(INVALID)?.value != Value::Bool(true) {
                opacity = 0.;
                break;
            }
            opacity *= f
                .values
                .get(&id.at("opacity"))
                .ok_or(INVALID)?
                .value
                .number()?
                / 255.;
            opacity *= self.fade_alpha(f, Some(id));
            at = self.layer(id)?.parent;
        }
        Ok(opacity.round() as u8)
    }
    // P0の試写、書き出し、一覧で同じ舞台・時刻を使う。
    pub fn screen_layers(&self, time: f64) -> Checked<Vec<(&Layer, u8)>> {
        let stage = self.selected_stage();
        if !time.is_finite() {
            return Err(INVALID);
        }
        if self.world.items.len() == 1
            && self.layers.iter().all(|l| {
                l.content == Content::Raster
                    && l.parent.is_none()
                    && self.keys(&l.uid().at("visible")).is_empty()
            })
        {
            return Ok(self
                .layers_in(stage)
                .filter(|l| l.visible && l.shown_at(time))
                .map(|l| (l, self.opacity(l, time)))
                .collect());
        }
        let mut cache = Cache::default();
        let f = evaluate(self, stage, time.into(), &mut cache)?;
        let mut out = vec![];
        for l in self.layers_in(stage).filter(|l| {
            l.is_gradient() || matches!(l.content, Content::Raster | Content::Vector(_))
        }) {
            let opacity = self.layer_opacity(f, l)?;
            if opacity > 0 {
                out.push((l, opacity))
            }
        }
        Ok(out)
    }
    // Match blend.hlsl source-over, including its rounding after each layer.
    pub fn sample(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.size().0 || y >= self.size().1 {
            return None;
        }
        if let Some(frame) = self.with_pixels_at(self.workspace.time) {
            return frame.sample(x, y);
        }
        let mut dst = if self.white { [255u32; 4] } else { [0; 4] };
        let stage = self.selected_stage();
        let mut cache = Cache::default();
        let merged = if self
            .layers_in(stage)
            .any(|l| l.clip || l.mask.is_some() || l.blend != Blend::Normal)
        {
            let frame = evaluate(self, stage, self.workspace.time.into(), &mut cache).ok()?;
            region::Composite::around(x, y)
                .update(self, stage, frame)
                .ok()?
        } else {
            BTreeMap::new()
        };
        for (l, opacity) in self.screen_layers(self.workspace.time).ok()? {
            let (l, opacity) = match merged.get(&l.id) {
                Some(None) => continue,
                Some(Some(flat)) => (flat, 255),
                None => (l, opacity),
            };
            let src = match &l.content {
                _ if l.is_gradient() => {
                    let f = evaluate(self, stage, self.workspace.time.into(), &mut cache).ok()?;
                    gradient::Gradient::read(|k| placement::value(f, l.uid(), k))?.pixel(
                        x,
                        y,
                        drawing::placed(l, Some(f), self.size()),
                        l.gradient_area.as_deref(),
                    )
                }
                Content::Vector(lines) => drawing::pixel(
                    &drawing::at_frame(lines, drawing::frame_number(self, self.workspace.time)),
                    [x as f64 + 0.5, y as f64 + 0.5],
                ),
                _ => l.screen_pixel(self.size(), x, y),
            };
            let a = u32::from(src[3]) * u32::from(opacity);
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
        if !time.is_finite() {
            return None;
        }
        let a = Id(Kind::Layer, target).at(property);
        self.layer(a.0).ok()?;
        if let Some((v, _)) = self.motion.sample(&a, time.into()).ok()? {
            return v.number().ok();
        }
        self.read_value(&a).ok()?.number().ok()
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
    surface_start: bool,
    scalar: bool,
    from_vector: bool,
    path: Vec<([f32; 2], f32)>,
    raw: Option<([f32; 2], f32)>,
    distance: f32,
    next: f32,
    seed: u32,
    grid: Option<f32>,
    layer: usize,
    brush: Brush,
    last: [f32; 2],
    pressure: f32,
    before: Tiles,
    coverage: BTreeMap<u64, Vec<u8>>,
}
enum Change {
    Selection(Option<region::Region>),
    Restore(Box<Project>),
    Paint(Id, Tiles, u64),
    Batch(Box<Project>),
}
/// 一つの操作で試した変更を、最初の一手にまとめる。
pub struct EditGroup {
    depth: usize,
    redo: Vec<Change>,
}
impl EditGroup {
    pub fn begin(editor: &mut Editor) -> Self {
        Self {
            depth: editor.undo.len(),
            redo: std::mem::take(&mut editor.redo),
        }
    }
    pub fn compact(&self, editor: &mut Editor) {
        editor.undo.truncate(self.depth + 1);
    }
    pub fn finish(self, editor: &mut Editor, cancel: bool) -> bool {
        self.compact(editor);
        let changed = editor.undo.len() > self.depth;
        if cancel && changed {
            editor.undo();
        }
        if cancel || !changed {
            editor.redo = self.redo;
        }
        cancel && changed
    }
}
pub struct Editor {
    pub selection: Option<region::Region>,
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
            selection: None,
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
    pub fn accept_selection(&mut self, area: region::Region) {
        self.undo
            .push(Change::Selection(self.selection.replace(area)));
        self.redo.clear();
    }
    pub fn selection_history(&self, undo: bool) -> bool {
        matches!(
            if undo {
                self.undo.last()
            } else {
                self.redo.last()
            },
            Some(Change::Selection(_))
        )
    }
    pub fn clear_stage_selection(&mut self) {
        self.selection = None;
        for stack in [&mut self.undo, &mut self.redo] {
            stack.retain(|c| !matches!(c, Change::Selection(_)));
        }
    }
    fn swap(&mut self, c: &mut Change) {
        let p = &mut self.project;
        let high = p.issued.clone();
        let next = p.next;
        let last_id = p.motion.last_id;
        match c {
            Change::Selection(area) => {
                std::mem::swap(&mut self.selection, area);
                return;
            }
            Change::Restore(old) => std::mem::swap(p, old.as_mut()),
            Change::Paint(id, tiles, rev) => {
                std::mem::swap(&mut p.revision, rev);
                let layer = p
                    .layers
                    .iter_mut()
                    .find(|l| l.uid() == *id)
                    .expect("描画先");
                for (k, t) in tiles {
                    {
                        let tiles = &mut layer.tiles;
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
            Change::Batch(old) => {
                let selected = old.workspace.selected;
                if old.selected_stage() != p.selected_stage() {
                    let dest = old.selected_stage();
                    let previous = old.workspace.clone();
                    let selection = p.stage_selection();
                    p.remember_stage(selection);
                    old.workspace = p.workspace.clone();
                    let known = old.workspace.stage_views.contains_key(&dest);
                    if !known {
                        if let Some(view) = previous.stage_views.get(&dest) {
                            old.workspace.stage_views.insert(dest, view.clone());
                        }
                        old.workspace.time = previous.time;
                        old.workspace.zoom = previous.zoom;
                        old.workspace.pan = previous.pan;
                    } else {
                        let _ = old.visit(dest);
                    }
                } else {
                    old.workspace = p.workspace.clone();
                }
                old.workspace.selected = selected;
                old.name.clone_from(&p.name);
                std::mem::swap(p, old.as_mut());
            }
        }
        for (k, v) in high {
            let n = p.issued.entry(k).or_default();
            *n = (*n).max(v)
        }
        p.next = p.next.max(next);
        p.motion.last_id = p.motion.last_id.max(last_id);
        p.stamp = eval::Stamp::default();
    }
    pub fn restore(&mut self, mut saved: Project) {
        saved.keep_numbers(&self.project);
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
#[cfg(test)]
mod tests;

#[cfg(test)]
mod f0;
#[cfg(test)]
mod performance;
