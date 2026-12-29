use super::*;
use std::any::{Any, TypeId};
pub(super) type Resources = HashMap<TypeId, Box<dyn Any + Send>>;
use theo_core::{Frame, Layer};

pub struct Input<'a> {
    pub draft: bool,
    pub project: &'a Project,
    pub frame: &'a Frame,
    pub layer: Option<&'a Layer>,
}
pub struct Gpu<'a> {
    pub device: &'a Device,
    pub queue: &'a Queue,
    pub encoder: &'a mut CommandEncoder,
    pub stride: u32,
    pub(super) resources: &'a mut Resources,
}
impl Gpu<'_> {
    /// 同じ描画器で最初に使うときだけ準備する。release_images で全型を手放す。
    pub fn store<T: Send + 'static>(&mut self, prepare: impl FnOnce(&Self) -> T) -> &mut T {
        let id = TypeId::of::<T>();
        if !self.resources.contains_key(&id) {
            let value = prepare(self);
            self.resources.insert(id, Box::new(value));
        }
        self.resources.get_mut(&id).unwrap().downcast_mut().unwrap()
    }
}
pub type Draw = fn(&Input, &mut Gpu, &Texture) -> Result<()>;
pub type Effect = fn(&Input, &mut Gpu, &Buffer, &Buffer) -> Result<()>;

pub enum Pass {
    Draw(Draw),
    Effect(Effect),
}
pub struct Step {
    pub name: &'static str,
    pub key: Vec<u8>,
    pub pass: Pass,
}
pub type Feature = fn(&Input, &mut Vec<Step>) -> Result<()>;

#[derive(PartialEq)]
pub(super) struct Stamp {
    pub layer: Option<u64>,
    pub name: &'static str,
    pub opacity: u8,
    pub effect: bool,
    pub key: Vec<u8>,
}
type Sources = HashMap<(Option<u64>, &'static str), (Vec<u8>, Texture)>;
#[derive(Default)]
pub(super) struct Images {
    pub sources: Sources,
    pub steps: Vec<Stamp>,
    pub effects: HashMap<usize, Buffer>,
    pub output: Option<Buffer>,
    pub display: Option<DisplayImage>,
    pub context: Option<(String, Id, u32, u32, u32, bool)>,
}
impl Renderer {
    pub fn register(&mut self, feature: Feature) {
        self.features.push(feature);
        self.release_images();
    }
}

pub(super) fn features() -> Vec<Feature> {
    vec![
        scene::feature,
        crate::drawing::drawing,
        crate::placement::feature,
        crate::effects::feature,
    ]
}
