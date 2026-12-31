use super::*;
use serde::{Deserializer, Serializer};
use std::collections::BTreeSet;

pub type Checked<T> = Result<T, &'static str>;
pub const INVALID: &str = "作品の一部を読み込めません";
pub const MISSING: &str = "参照先がありません。選び直してください。";
pub const CYCLE: &str = "つながりが輪になります。";
pub const LOCKED: &str = "固定されているため変更できません。";
pub const FIRST: Id = Id(Kind::Stage, 1);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub enum Kind {
    Stage,
    Object,
    Layer,
    Camera,
    Light,
    Sky,
    Material,
    Binding,
    Effect,
    EffectUse,
    Paint,
    Cell,
    Graph,
    Node,
    Wire,
    Correction,
    Asset,
    Reference,
    Note,
    Measurement,
    Variant,
    Key,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct Id(pub Kind, pub u64);
impl Serialize for Id {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{:?}:{}", self.0, self.1))
    }
}
impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let t = String::deserialize(d)?;
        let (kind, num) = t.split_once(':').ok_or_else(|| D::Error::custom(INVALID))?;
        let k =
            Kind::deserialize(serde_json::Value::String(kind.into())).map_err(D::Error::custom)?;
        let n = num.parse::<u64>().map_err(D::Error::custom)?;
        if n == 0 || n.to_string() != num {
            return Err(D::Error::custom(INVALID));
        }
        Ok(Self(k, n))
    }
}
impl Id {
    pub fn at(self, key: &str) -> Addr {
        Addr(self, key.into())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct Addr(pub Id, pub String);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Number(f64),
    Text(String),
    Choice(String),
    Vec2([f64; 2]),
    Vec3([f64; 3]),
    Color([f64; 4]),
    Time(Time),
    Ref(Option<Id>),
    Address(Addr),
    List(Vec<Id>),
    Points(Vec<[f64; 2]>),
    Palette(Vec<(f64, [f64; 4])>),
    Frames(Vec<(Id, Time)>),
    Element(Id, String),
    Grid { width: u32, points: Vec<[f64; 2]> },
    Blob(String),
}
impl Value {
    pub fn number(&self) -> Checked<f64> {
        if let Self::Number(v) = self {
            Ok(*v)
        } else {
            Err(INVALID)
        }
    }
    pub fn id(&self) -> Option<Id> {
        if let Self::Ref(v) = self { *v } else { None }
    }
    pub(crate) fn refs(&self) -> Vec<Id> {
        match self {
            Self::Ref(Some(id)) | Self::Address(Addr(id, _)) | Self::Element(id, _) => vec![*id],
            Self::List(ids) => ids.clone(),
            Self::Frames(fs) => fs.iter().map(|f| f.0).collect(),
            _ => vec![],
        }
    }
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Blend {
    #[default]
    Normal,
    Add,
    Multiply,
    Screen,
    Overlay,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ink {
    pub version: u32,
    pub tip: String,
    pub image: Option<Id>,
    pub color: [u8; 4],
    pub spacing: f64,
    pub pressure: Vec<[f64; 2]>,
    pub scatter: f64,
    pub mix: f64,
    pub seed: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub xy: [f64; 2],
    pub handles: [[f64; 2]; 2],
    pub width: f64,
    pub density: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Line {
    #[serde(default)]
    pub style: crate::drawing::Style,
    pub id: u64,
    pub points: Vec<Point>,
    pub closed: bool,
    pub ink: Ink,
    pub fill: Option<[u8; 4]>,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
pub enum Content {
    #[default]
    Raster,
    Scene3D,
    Folder,
    Vector(Vec<Line>),
    Text,
    Shape,
    Image,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub id: Id,
    pub stage: Option<Id>,
    pub order: i64,
    pub values: BTreeMap<String, Value>,
    #[serde(default, flatten)]
    pub extra: Extra,
}
pub type Extra = BTreeMap<String, serde_json::Value>;
impl Item {
    pub fn new(id: Id, stage: Option<Id>) -> Self {
        Self {
            id,
            stage,
            order: 0,
            values: BTreeMap::new(),
            extra: Extra::new(),
        }
    }
    pub fn with(mut self, s: &str, v: Value) -> Self {
        self.values.insert(s.into(), v);
        self
    }
    pub fn link(&self, s: &str) -> Option<Id> {
        self.values.get(s).and_then(Value::id)
    }
    pub fn address(&self, s: &str) -> Checked<&Addr> {
        match self.values.get(s) {
            Some(Value::Address(a)) => Ok(a),
            _ => Err(MISSING),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct World {
    pub clips: crate::storage::clips::Session,
    pub items: BTreeMap<Id, Arc<Item>>,
    pub assets: BTreeMap<String, AssetFile>,
}
impl Default for World {
    fn default() -> Self {
        Self {
            clips: Default::default(),
            items: BTreeMap::from([(FIRST, Arc::new(Item::new(FIRST, None)))]),
            assets: BTreeMap::new(),
        }
    }
}
pub fn digest(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(data))
}
impl Project {
    pub fn item(&self, id: Id) -> Checked<&Item> {
        self.world.items.get(&id).map(AsRef::as_ref).ok_or(MISSING)
    }
    pub fn every_item(&self) -> impl Iterator<Item = &Item> {
        self.world.items.values().map(AsRef::as_ref)
    }
    pub fn items(&self, kind: Kind) -> impl Iterator<Item = &Item> {
        self.world
            .items
            .values()
            .map(AsRef::as_ref)
            .filter(move |x| x.id.0 == kind)
    }
    pub fn layers_in(&self, stage: Id) -> impl Iterator<Item = &Layer> {
        self.layers.iter().filter(move |l| l.stage == stage)
    }
    pub fn layer(&self, id: Id) -> Checked<&Layer> {
        self.layers.iter().find(|l| l.uid() == id).ok_or(MISSING)
    }
    pub fn asset_file(&self, id: Id) -> Checked<&AssetFile> {
        match self.item(id)?.values.get("content") {
            Some(Value::Blob(k)) => self.world.assets.get(k).ok_or(MISSING),
            _ => Err(MISSING),
        }
    }
    pub fn stage_of(&self, id: Id) -> Checked<Option<Id>> {
        Ok(match id.0 {
            Kind::Stage => Some(self.item(id)?.id),
            Kind::Layer => Some(self.layer(id)?.stage),
            _ => self.item(id)?.stage,
        })
    }
    pub fn fixed(&self) -> BTreeSet<Id> {
        self.items(Kind::Object)
            .filter(|i| i.values.get("fixed") == Some(&Value::Bool(true)))
            .map(|i| i.id)
            .chain(self.layers.iter().filter(|l| l.fixed).map(Layer::uid))
            .collect()
    }
}
impl Layer {
    pub fn uid(&self) -> Id {
        Id(Kind::Layer, self.id)
    }
    pub fn screen(id: u64, stage: Id, name: String, content: Content) -> Self {
        Self {
            stage,
            content,
            ..Self::new(id, name)
        }
    }
}
