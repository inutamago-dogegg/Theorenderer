//! 一枚ずつ描いた絵を、一つの動く絵として扱う。
//! 組に「reel」を付け、中の絵の start と end を組の頭からの時刻として読む。
use super::*;

/// 中の絵がそろって従う値。絵ごとには持たない。
pub const POSE: [&str; 5] = ["position.x", "position.y", "rotation", "scale.x", "scale.y"];
/// 一枚ごとに持つ値。
pub(crate) const OWN: [&str; 5] = ["start", "end", "pivot.x", "pivot.y", "pivot.rotation"];
/// コマの境目で、秒への換算の誤差を拾わないための幅。
const EDGE: f64 = 1e-6;

impl Layer {
    pub fn is_reel(&self) -> bool {
        self.content == Content::Folder && self.values.contains_key("reel")
    }
    fn time(&self, name: &str) -> Option<f64> {
        match self.values.get(name) {
            Some(Value::Time(t)) => Some(t.seconds()),
            _ => None,
        }
    }
    /// 絵を見せる区間。片方でも決まっていなければない。
    pub fn exposure(&self) -> Option<[f64; 2]> {
        Some([self.time("start")?, self.time("end")?])
    }
}
impl Project {
    /// この絵が入っている動く絵。
    pub fn reel_of(&self, l: &Layer) -> Option<&Layer> {
        self.layer(l.parent?).ok().filter(|f| f.is_reel())
    }
    /// 動く絵の中の絵。見せる順に並べる。
    pub fn pictures(&self, reel: Id) -> Vec<&Layer> {
        let mut all: Vec<_> = self
            .layers
            .iter()
            .filter(|l| l.parent == Some(reel) && l.exposure().is_some())
            .collect();
        all.sort_by(|a, b| a.exposure().unwrap()[0].total_cmp(&b.exposure().unwrap()[0]));
        all
    }
    /// 一回りの秒数。
    pub fn reel_length(&self, reel: Id) -> f64 {
        self.layers
            .iter()
            .filter(|l| l.parent == Some(reel))
            .filter_map(Layer::exposure)
            .fold(0., |end, [_, b]| end.max(b))
    }
    /// 作品の時刻を、動く絵の頭からの時刻に直す。
    pub fn reel_time(&self, reel: &Layer, seconds: f64) -> f64 {
        let length = self.reel_length(reel.uid());
        let t = seconds - reel.time("start").unwrap_or(0.) + EDGE;
        if length <= 0. {
            return t;
        }
        if matches!(reel.values.get("reel"), Some(Value::Choice(s)) if s == "once") {
            t.min(length - EDGE)
        } else {
            t.rem_euclid(length)
        }
    }
    pub fn shown_at(&self, l: &Layer, seconds: f64) -> bool {
        l.shown_at(match self.reel_of(l) {
            Some(reel) => self.reel_time(reel, seconds),
            None => seconds,
        })
    }
    pub(crate) fn follow_reels(&self, frame: &mut Frame) {
        for reel in self.layers_in(frame.stage).filter(|l| l.is_reel()) {
            for name in POSE {
                let Some(v) = frame.values.get(&reel.uid().at(name)).cloned() else {
                    continue;
                };
                for l in self.layers.iter().filter(|l| l.parent == Some(reel.uid())) {
                    frame.values.insert(l.uid().at(name), v.clone());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wings(mode: &str) -> Project {
        let mut e = Editor::new(Project::new("鳥".into(), 128, 128).unwrap());
        let reel = Id(Kind::Layer, 2);
        let mut second = Layer::screen(3, FIRST, "2枚目".into(), Content::Raster);
        second.parent = Some(reel);
        let first = e.project().layers()[0].uid();
        let t = |n| Value::Time(Time::fraction(n, 30).unwrap());
        second.values.insert("start".into(), t(3));
        second.values.insert("end".into(), t(9));
        let mut folder = Layer::screen(2, FIRST, "鳥".into(), Content::Folder);
        folder
            .values
            .insert("reel".into(), Value::Choice(mode.into()));
        e.manual(vec![
            Op::Layer(Box::new(folder), 1),
            Op::Layer(Box::new(second), 1),
            Op::Set(first.at("parent"), Value::Ref(Some(reel))),
            Op::Set(first.at("start"), t(0)),
            Op::Set(first.at("end"), t(3)),
        ])
        .unwrap();
        e.project().clone()
    }
    fn seen(p: &Project, frame: u64) -> Vec<u64> {
        p.screen_layers(frame as f64 / 30.)
            .unwrap()
            .iter()
            .map(|(l, _)| l.id)
            .collect()
    }
    #[test]
    fn every_frame_shows_one_picture_and_the_round_repeats() {
        let p = wings("repeat");
        for n in 0..600 {
            assert_eq!(seen(&p, n), [if n % 9 < 3 { 1 } else { 3 }], "{n}");
        }
        let p = wings("once");
        assert_eq!(seen(&p, 2), [1]);
        for n in [3, 8, 9, 200] {
            assert_eq!(seen(&p, n), [3], "{n}");
        }
    }
    #[test]
    fn moving_the_reel_carries_every_picture() {
        let mut e = Editor::new(wings("repeat"));
        let reel = Id(Kind::Layer, 2);
        e.manual(vec![
            Op::PutKey(Key::new(
                0,
                reel.at("position.x"),
                0.0.into(),
                Value::Number(0.),
            )),
            Op::PutKey(Key::new(
                0,
                reel.at("position.x"),
                1.0.into(),
                Value::Number(60.),
            )),
        ])
        .unwrap();
        let mut cache = Cache::default();
        for t in [0., 0.5, 1.] {
            let f = evaluate(e.project(), FIRST, t.into(), &mut cache).unwrap();
            for id in [1, 3] {
                let v = &f.values[&Id(Kind::Layer, id).at("position.x")].value;
                assert!((v.number().unwrap() - 60. * t).abs() < 1e-9);
            }
        }
    }
}
