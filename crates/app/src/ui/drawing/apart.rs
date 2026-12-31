//! 同じレイヤーに描いた形の一つだけを動かす。
use super::*;

/// 選んだ形を、見た目を変えずに一つのレイヤーへ分ける操作。
pub(in crate::ui) struct Apart {
    ops: Vec<Op>,
    to: u64,
}

fn overlap(a: &Line, b: &Line) -> bool {
    let area = |l: &Line| {
        let [lo, hi] = geo::bounds(&geo::flatten(l));
        Rect::from_min_max(
            pos2(lo[0] as f32, lo[1] as f32),
            pos2(hi[0] as f32, hi[1] as f32),
        )
        .expand(1.)
    };
    area(a).intersects(area(b))
}
fn name(lines: &[Line]) -> &'static str {
    match lines {
        [l] if l.style.rectangle.is_some() => "長方形",
        [l] if !l.closed => "線",
        _ => "形",
    }
}
/// 選んだ線を下、本人、上の三つに分ける。重なりの順やくり抜きが変わる時は分けない。
fn sort(lines: &[Line], chosen: impl Fn(u64) -> bool) -> Option<[Vec<Line>; 3]> {
    let mut take: Vec<_> = lines.iter().map(|l| chosen(l.id)).collect();
    // 一色に合成した形と、同じ輪郭の組は、まとめて動かす。
    let tied = |i: usize| {
        let (a, b) = (&lines[i - 1], &lines[i]);
        let group = |l: &Line| l.style.contour.as_ref().map(|c| c.group);
        b.style.unite || group(a).is_some() && group(a) == group(b)
    };
    for i in (1..lines.len()).chain((1..lines.len()).rev()) {
        if tied(i) && (take[i] || take[i - 1]) {
            (take[i], take[i - 1]) = (true, true);
        }
    }
    let last = take.iter().rposition(|t| *t)?;
    let mut parts = [vec![], vec![], vec![]];
    for (i, l) in lines.iter().enumerate() {
        let part = if take[i] {
            1
        } else {
            usize::from(i > last) * 2
        };
        // くり抜きは、下にある全部の形に効く。
        let others = (0..3).filter(|&n| n != part).flat_map(|n| &parts[n]);
        if l.style.cut && others.into_iter().any(|b| overlap(b, l)) {
            return None;
        }
        if part == 0 && parts[1].iter().any(|b| overlap(b, l)) {
            return None;
        }
        parts[part].push(l.clone());
    }
    (!parts[0].is_empty() || !parts[2].is_empty()).then_some(parts)
}
impl Doc {
    /// 描いた形の一つを選んでいて、レイヤーにほかの形もある時だけ返す。
    pub(in crate::ui) fn apart(&self) -> Option<Apart> {
        let state = &self.state.drawing;
        let (layer, line) = state.selected?;
        let p = self.editor.project();
        let i = self.selected_index();
        let l = &p.layers()[i];
        if !self.state.selection.is_empty()
            || l.id != layer
            || l.fixed
            || l.clip
            || l.mask.is_some()
            || group(l).is_some()
            || l.values.contains_key("mechanism")
            || p.referenced(i)
        {
            return None;
        }
        let also = &state.also_selected;
        let [below, own, above] = sort(vector(l)?, |id| id == line || also.contains(&(layer, id)))?;
        let mut next = p.next_id(Kind::Layer).1;
        let mut ops = vec![];
        let mut to = layer;
        let mut at = i + 1;
        let mut add = |lines: Vec<Line>, name: String| {
            let mut new = l.clone();
            new.id = next;
            new.name = name;
            new.content = Content::Vector(lines);
            ops.push(Op::Layer(Box::new(new), at));
            next += 1;
            at += 1;
            next - 1
        };
        let first = if below.is_empty() {
            own
        } else {
            to = add(own.clone(), name(&own).into());
            below
        };
        if !above.is_empty() {
            let name = name(&above).into();
            add(above, name);
        }
        ops.push(Op::Lines(l.uid(), first));
        Some(Apart { ops, to })
    }
    /// 選んだ形だけに付ける操作へ直し、分ける操作と一度の取り消しにまとめて行う。
    pub(in crate::ui) fn apply_apart(&mut self, apart: Option<Apart>, mut ops: Vec<Op>) {
        let Some(mut apart) = apart else {
            self.apply_ops(ops);
            return;
        };
        let from = self.editor.project().workspace.selected;
        for op in &mut ops {
            if let Op::PutKey(k) = op
                && k.target == theo_core::Id(Kind::Layer, from)
            {
                k.target.1 = apart.to;
            }
        }
        apart.ops.extend(ops);
        let revision = self.editor.project().revision;
        self.apply_ops(apart.ops);
        if self.editor.project().revision == revision {
            return;
        }
        self.editor.workspace().selected = apart.to;
        self.reveal = true;
        let state = &mut self.state.drawing;
        for (layer, _) in state.selected.iter_mut().chain(&mut state.also_selected) {
            *layer = apart.to;
        }
    }
    /// 自動記録中に形を引いた時は、形を描き直さず、そのコマの位置として残す。
    pub(super) fn record_shape_move(&mut self, by: XY) -> bool {
        let apart = self.apart();
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        let alone = vector(l).is_some_and(|v| v.len() == 1);
        if !self.state.motion.auto || apart.is_none() && !alone {
            return false;
        }
        let id = p.reel_of(l).unwrap_or(l).uid();
        let ops: Vec<_> = ["position.x", "position.y"]
            .into_iter()
            .zip(by)
            .filter(|(_, by)| *by != 0.)
            .filter_map(|(field, by)| {
                let a = id.at(field);
                let now = p.read_value(&a).ok()?.number().ok()?;
                Some(Op::Set(a, Value::Number(now + by)))
            })
            .collect();
        if let Some(ops) = motion::transform(self, ops) {
            self.apply_apart(apart, ops);
        }
        true
    }
}
