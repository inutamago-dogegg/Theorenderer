use super::{Addr, BTreeMap, Checked, Item, Kind, MISSING, Project, Value};
use std::sync::LazyLock;
mod compare;
mod drawing;
mod motion;
mod nodes;
pub mod references;
mod scene;
use Kind::*;
#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Number,
    Int,
    Bool,
    Text,
    Choice(&'static [&'static str]),
    Color,
    Vec2,
    Vec3,
    Time,
    Ref(Kind),
    Address,
    Points,
    Grid,
    Frames,
    Palette,
    Element,
    Blob,
    List(Kind),
    Dynamic,
}
#[derive(Debug)]
pub struct Field {
    pub kind: Kind,
    pub name: &'static str,
    pub label: &'static str,
    pub ty: Type,
    pub unit: &'static str,
    pub range: Option<(f64, f64)>,
    pub initial: Option<Value>,
    pub key: bool,
    pub wire: bool,
    pub correction: bool,
}
pub type Fields = BTreeMap<(Kind, &'static str), Field>;
static ALL: LazyLock<Fields> = LazyLock::new(|| {
    let mut m = Fields::new();
    for add in [
        scene::fields,
        drawing::fields,
        motion::fields,
        nodes::fields,
        references::fields,
        compare::fields,
    ] {
        add(&mut m)
    }
    for kind in [Kind::Object, Kind::Layer] {
        add(
            &mut m,
            [
                field(
                    kind,
                    "pivot.mode",
                    "支点",
                    Type::Choice(&["center", "each", "placed"]),
                )
                .default_value(Value::Choice("center".into())),
                field(kind, "pivot.x", "支点 X", Type::Number),
                field(kind, "pivot.y", "支点 Y", Type::Number),
            ],
        );
    }
    add(
        &mut m,
        [field(Kind::Object, "pivot.z", "支点 Z", Type::Number)],
    );
    add(
        &mut m,
        [field(
            Kind::Layer,
            "pivot.rotation",
            "回転の基準",
            Type::Number,
        )],
    );
    m
});
fn field(k: Kind, n: &'static str, l: &'static str, t: Type) -> Field {
    Field {
        kind: k,
        name: n,
        label: l,
        ty: t,
        unit: "",
        range: None,
        initial: None,
        key: false,
        wire: false,
        correction: false,
    }
}
fn num(k: Kind, n: &'static str, l: &'static str, u: &'static str, v: f64) -> Field {
    let mut f = field(k, n, l, Type::Number)
        .animated()
        .default_value(Value::Number(v));
    f.unit = u;
    f
}
fn flag(k: Kind, n: &'static str, l: &'static str, b: bool) -> Field {
    field(k, n, l, Type::Bool).default_value(Value::Bool(b))
}
fn link(k: Kind, n: &'static str, l: &'static str, to: Kind) -> Field {
    field(k, n, l, Type::Ref(to)).default_value(Value::Ref(None))
}
fn color(k: Kind, n: &'static str, l: &'static str) -> Field {
    field(k, n, l, Type::Color)
        .animated()
        .default_value(Value::Color([1.; 4]))
}
fn text(k: Kind, n: &'static str, l: &'static str) -> Field {
    field(k, n, l, Type::Text).default_value(Value::Text(String::new()))
}
fn add(m: &mut Fields, fs: impl IntoIterator<Item = Field>) {
    for f in fs {
        assert!(
            m.insert((f.kind, f.name), f).is_none(),
            "項目名が重複しています"
        )
    }
}
impl Field {
    fn animated(mut self) -> Self {
        self.key = true;
        self.wire = true;
        self.correction = matches!(
            self.ty,
            Type::Number | Type::Color | Type::Vec2 | Type::Vec3
        );
        self
    }
    fn default_value(mut self, v: Value) -> Self {
        self.initial = Some(v);
        self
    }
    fn range(mut self, a: f64, b: f64) -> Self {
        self.range = Some((a, b));
        self
    }
    pub fn check(&self, v: &Value) -> Checked<()> {
        use Value as V;
        let color = |c: &[f64; 4]| c.iter().all(|x| (0.0..=1.).contains(x));
        let ok = match (&self.ty, v) {
            (Type::Number, V::Number(n)) => {
                n.is_finite() && self.range.is_none_or(|(a, b)| *n >= a && *n <= b)
            }
            (Type::Choice(s), V::Choice(x)) => s.contains(&x.as_str()),
            (Type::Ref(k), V::Ref(id)) => id.is_none_or(|x| x.0 == *k),
            (Type::List(k), V::List(l)) => l.iter().all(|x| x.0 == *k),
            (Type::Bool, V::Bool(_))
            | (Type::Int, V::Int(_))
            | (Type::Text, V::Text(_))
            | (Type::Address, V::Address(_)) => true,
            (Type::Time, V::Time(t)) => t.valid(),
            (Type::Color, V::Color(c)) => color(c),
            (Type::Vec2, V::Vec2(p)) => p.iter().all(|x| x.is_finite()),
            (Type::Vec3, V::Vec3(p)) => p.iter().all(|x| x.is_finite()),
            (Type::Blob, V::Blob(k)) => {
                k.len() == 64
                    && k.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            }
            (Type::Points, V::Points(p)) => p.iter().flatten().all(|x| x.is_finite()),
            (Type::Grid, V::Grid { width, points }) => {
                *width > 0
                    && !points.is_empty()
                    && points.len().is_multiple_of(*width as usize)
                    && points.iter().flatten().all(|x| x.is_finite())
            }
            (Type::Frames, V::Frames(f)) => f
                .iter()
                .all(|(id, t)| id.0 == Asset && t.valid() && t.seconds() > 0.),
            (Type::Palette, V::Palette(p)) => p.iter().all(|(x, c)| x.is_finite() && color(c)),
            (Type::Element, V::Element(id, k)) => matches!(id.0, Node | Layer) && !k.is_empty(),
            (Type::Dynamic, V::Vec2(v)) => v.iter().all(|x| x.is_finite()),
            (Type::Dynamic, V::Vec3(v)) => v.iter().all(|x| x.is_finite()),
            (Type::Dynamic, V::Number(x)) => x.is_finite(),
            (Type::Dynamic, V::Color(c)) => c.iter().all(|x| x.is_finite()),
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err("項目の種類と値の範囲を確認してください。")
        }
    }
}
pub fn fields_for(kind: Kind) -> impl Iterator<Item = &'static Field> {
    ALL.range((kind, "")..=(kind, "\u{10ffff}")).map(|(_, f)| f)
}
pub fn lookup(a: &Addr) -> Checked<&'static Field> {
    fields_for(a.0.0)
        .find(|f| f.name == a.1)
        .ok_or("未対応の項目です。アプリを更新してください。")
}
/// 計算の値を何倍して項目に入れるか。レイヤーの不透明度は0〜255で保存するが、
/// 割合やほかの不透明度と同じ0〜1で計算できるようにする。
pub fn wire_scale(a: &Addr) -> f64 {
    if a.0.0 == Kind::Layer && a.1 == "opacity" {
        255.
    } else {
        1.
    }
}
fn each(v: Value, change: impl Fn(f64) -> f64) -> Value {
    match v {
        Value::Color([r, g, b, a]) => Value::Color([change(r), change(g), change(b), a]),
        v => v,
    }
}
impl Project {
    /// 文字と画面の部品の色は、画面で見える値のまま残している。ほかの色は明るさに比例した値。
    pub fn keeps_seen_color(&self, a: &Addr) -> bool {
        match (a.0.0, a.1.as_str()) {
            (Kind::Node, "textColor") => true,
            (Kind::Layer, "color" | "outline" | "accent_color") => self.layer(a.0).is_ok_and(|l| {
                l.content != crate::Content::Shape
                    || matches!(l.values.get("panel_kind"), Some(Value::Text(t)) if !t.is_empty())
            }),
            _ => false,
        }
    }
    /// 残した値を、色見本や計算で使う、明るさに比例した値にする。
    pub fn light_color(&self, a: &Addr, v: Value) -> Value {
        if self.keeps_seen_color(a) {
            light(v)
        } else {
            v
        }
    }
    /// 色見本や計算の値を、その項目に残す値にする。
    pub fn kept_color(&self, a: &Addr, v: Value) -> Value {
        if self.keeps_seen_color(a) { seen(v) } else { v }
    }
}
pub fn light(v: Value) -> Value {
    each(v, |x| {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    })
}
pub fn seen(v: Value) -> Value {
    each(v, |x| {
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    })
}
impl Project {
    pub fn read_value(&self, a: &Addr) -> Checked<Value> {
        let f = lookup(a)?;
        let k = a.1.as_str();
        if a.0.0 == Key {
            let key = self
                .motion
                .keys
                .iter()
                .find(|key| key.id == a.0.1)
                .ok_or(MISSING)?;
            return Ok(if k == "time" {
                Value::Time(key.time)
            } else {
                key.value.clone()
            });
        }
        if a.0.0 == Layer {
            let l = self.layer(a.0)?;
            return Ok(match k {
                "name" => Value::Text(l.name.clone()),
                "opacity" => l
                    .values
                    .get(k)
                    .cloned()
                    .unwrap_or(Value::Number(l.opacity as f64)),
                "visible" => Value::Bool(l.visible),
                "fixed" => Value::Bool(l.fixed),
                "blend" => Value::Choice(format!("{:?}", l.blend)),
                "parent" => Value::Ref(l.parent),
                "mask" => Value::Ref(l.mask),
                "clip" => Value::Bool(l.clip),
                "protect_alpha" => Value::Bool(l.protect_alpha),
                _ => l
                    .values
                    .get(k)
                    .or(f.initial.as_ref())
                    .cloned()
                    .ok_or(MISSING)?,
            });
        }
        let i = self.item(a.0)?;
        if let Some(v) = i.values.get(k) {
            return Ok(v.clone());
        }
        if let Some(base) = inherit(i, k) {
            return self.read_value(&base);
        }
        f.initial.clone().ok_or(MISSING)
    }
}
pub(crate) fn inherit(i: &Item, k: &str) -> Option<Addr> {
    let base = match i.id.0 {
        Binding => "material",
        EffectUse => "effect",
        _ => return None,
    };
    let addr = i.link(base)?.at(k);
    (k != "name" && lookup(&addr).is_ok()).then_some(addr)
}
