use super::*;
#[derive(Default)]
pub(crate) struct Plan {
    pub down: Map<Addr, Set<Addr>>,
    pub wires: Map<Addr, (Id, Addr)>,
    pub adjustments: Map<Addr, Vec<Id>>,
    pub(super) timed: Set<Addr>,
    pub(super) children: Map<Id, Vec<Id>>,
}
impl Plan {
    pub fn new(p: &Project) -> Checked<Self> {
        let mut g = Self::default();
        for i in p.world.items.values() {
            let id = i.id;
            match id.0 {
                Kind::Wire => {
                    let from = i.address("from")?;
                    let to = i.address("to")?;
                    let (src, dst) = (lookup(from)?, lookup(to)?);
                    let color = from.0.0 == Kind::Node
                        && from.1 == "out"
                        && matches!(op(p.item(from.0)?), "color" | "gradient" | "gray");
                    ensure(
                        src.wire
                            && dst.wire
                            && (if color {
                                dst.ty == fields::Type::Color
                            } else {
                                src.ty == dst.ty
                            })
                            && (src.unit == dst.unit || src.unit.is_empty() || dst.unit.is_empty()),
                    )?;
                    ensure(!(to.0.0 == Kind::Node && to.1 == "out") && to.0.0 != Kind::Correction)?;
                    ensure(g.wires.insert(to.clone(), (id, from.clone())).is_none())?;
                    g.edge(from.clone(), to.clone());
                }
                Kind::Node => {
                    let out = id.at("out");
                    let inputs: &[&str] = match op(i) {
                        "hlsl" => &["input", "source"],
                        "time" => &[],
                        "color" => &["color"],
                        "spring" | "flow" => {
                            &["input", "offset", "bake", "fixedRange", "fixedValue"]
                        }
                        "array" => &["copies"],
                        "adjust" => &["shiftX"],
                        "wave" | "cycle" => &["period", "phase", "input", "clock", "offset"],
                        "noise" => &["input", "seed", "clock", "speed", "offset"],
                        "constant" | "coordinate" | "gray" => &["input"],
                        "brightness" => &["color"],
                        "range" => &["input", "low", "high", "min", "max"],
                        "curve" => &["input", "low", "high"],
                        "if" | "mix" => &["input", "other", "ratio"],
                        "gradient" => &["color", "end", "ratio"],
                        "base" => &[],
                        _ => &["input", "other"],
                    };
                    for n in inputs {
                        g.edge(id.at(n), out.clone());
                    }
                    if matches!(
                        op(i),
                        "spring" | "flow" | "time" | "wave" | "noise" | "cycle"
                    ) {
                        g.timed.insert(out.clone());
                    }
                    if op(i) == "base" {
                        let a = i.address("target")?;
                        g.edge(base(a), out.clone());
                        if !p.keys(a).is_empty() {
                            g.timed.insert(out);
                        }
                    }
                }
                Kind::Correction => {
                    let a = i.address("target")?;
                    g.adjustments.entry(a.clone()).or_default().push(id);
                    for n in ["delta", "enabled"] {
                        g.edge(id.at(n), a.clone())
                    }
                }
                Kind::Binding | Kind::EffectUse => {
                    for f in fields_for(id.0) {
                        if !i.values.contains_key(f.name)
                            && let Some(a) = inherit(i, f.name)
                        {
                            g.edge(a, id.at(f.name));
                        }
                    }
                }
                Kind::Object => {
                    if let Some(parent) = i.link("parent") {
                        g.children.entry(parent).or_default().push(id);
                    }
                }
                _ => {}
            }
        }
        for v in g.adjustments.values_mut() {
            v.sort_by_key(|id| (p.world.items[id].order, *id))
        }
        for id in p
            .items(Kind::Object)
            .map(|i| i.id)
            .chain(p.layers().iter().map(|l| l.uid()))
        {
            for axis in ["x", "y", "z"] {
                if axis == "z" && id.0 == Kind::Layer {
                    continue;
                }
                g.edge(
                    id.at(&format!("motion.{axis}")),
                    id.at(&format!("position.{axis}")),
                );
                g.edge(id.at("motion.size"), id.at(&format!("scale.{axis}")));
            }
        }
        for k in p.motion.keys.iter() {
            if matches!(k.target.0, Kind::Object | Kind::Layer) {
                g.edge(k.target.at("motion.speed"), k.addr());
            }
            g.timed.insert(k.addr());
        }
        Ok(g)
    }
    fn edge(&mut self, a: Addr, b: Addr) {
        self.down.entry(a).or_default().insert(b);
    }
    pub(super) fn expand(&self, initial: Vec<Addr>) -> Set<Addr> {
        let mut todo = initial;
        let mut seen = Set::new();
        while let Some(a) = todo.pop() {
            if seen.insert(a.clone())
                && let Some(list) = self.down.get(&a)
            {
                todo.extend(list.iter().cloned())
            }
        }
        seen
    }
}
pub(super) fn op(i: &Item) -> &str {
    if let Some(Value::Choice(s)) = i.values.get("op") {
        s
    } else {
        ""
    }
}
pub(super) fn base(a: &Addr) -> Addr {
    a.0.at(&format!("$base.{}", a.1))
}
