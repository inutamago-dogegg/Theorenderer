//! 描いたキャンバスを順につなぎ、一本の映像として見せる。
//! つないだ絵(カット)は、start と end の間だけ見え、中の時刻を自分の頭から数える。
use super::*;
use std::collections::BTreeMap as Map;

/// 秒への換算の誤差で、境目の一コマを取り違えないための幅。
const EDGE: f64 = 1e-6;
const JOINED: &str = "つないだ映像";

impl Layer {
    pub fn is_cut(&self) -> bool {
        self.stage_source().is_some() && self.extra.get("cut").is_some_and(|v| v == true)
    }
}
impl Project {
    /// つないだ順のカット。
    pub fn cuts(&self, stage: Id) -> Vec<&Layer> {
        let mut all: Vec<_> = self
            .layers_in(stage)
            .filter(|l| l.is_cut() && l.exposure().is_some())
            .collect();
        all.sort_by(|a, b| a.exposure().unwrap()[0].total_cmp(&b.exposure().unwrap()[0]));
        all
    }
    /// 置いたキャンバスの、今見せる時刻。見せない時はない。
    pub fn source_time(&self, l: &Layer, at: Time) -> Option<(Id, Time)> {
        let source = l.stage_source()?;
        let fps = self.fps.map_or(30., Time::seconds);
        let mut at = at;
        if l.is_cut() {
            let [start, end] = l.exposure()?;
            let seconds = at.seconds();
            if seconds < start - EDGE {
                return None;
            }
            // 次の絵が現れきるまでは、下に残す。
            if seconds >= end - EDGE
                && !self.cuts(l.stage).into_iter().any(|next| {
                    next.exposure()
                        .is_some_and(|[a, _]| (a - end).abs() < EDGE && self.entering(next, at))
                })
            {
                return None;
            }
            let frame = ((seconds - start) * fps).max(0.);
            let near = frame.round();
            at = if (frame - near).abs() < EDGE * fps {
                near / fps
            } else {
                frame / fps
            }
            .into();
        }
        let end = self.stage_duration(source);
        if at.seconds() < end {
            return Some((source, at));
        }
        l.hold_last()
            .then(|| (source, (((end * fps).ceil() - 1.).max(0.) / fps).into()))
    }
    /// 頭から付けた動きで、画面に現れる途中か。
    pub fn entering(&self, l: &Layer, at: Time) -> bool {
        let Some([start, end]) = l.exposure().filter(|_| l.is_cut()) else {
            return false;
        };
        let now = at.seconds();
        if now < start - EDGE || now >= end - EDGE {
            return false;
        }
        let near = start + 1.5 / self.fps.map_or(30., Time::seconds);
        ["opacity", "position.x", "position.y", "scale.x", "scale.y"]
            .into_iter()
            .any(|name| {
                let keys = self.keys(&l.uid().at(name));
                let value = |k: &Key| k.value.number().unwrap_or(0.);
                let time = |k: &Key| self.screen_time(l.uid(), k.time);
                let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
                    return false;
                };
                if time(first) > near {
                    return false;
                }
                let done = match name {
                    "opacity" if value(first) < 255. => {
                        keys.iter().find(|k| value(k) >= 255.).unwrap_or(last)
                    }
                    "scale.x" | "scale.y" if value(first) < 1. => {
                        keys.iter().find(|k| value(k) >= 1.).unwrap_or(last)
                    }
                    "position.x" | "position.y" if value(first) != value(last) => last,
                    _ => return false,
                };
                now < time(done) - EDGE
            })
    }
    /// 動きの速さを含めた、キーの見える時刻。
    fn screen_time(&self, id: Id, t: Time) -> f64 {
        t.seconds() / self.motion_factor(id, "motion.speed")
    }
    /// 作品のコマに合う時は、端数を持たない時刻で残す。
    fn on_frame(&self, seconds: f64) -> Time {
        let fps = self.fps.map_or(30., Time::seconds);
        let frame = (seconds * fps).round();
        if fps.fract() == 0. && (seconds * fps - frame).abs() < EDGE * fps {
            Time::fraction(frame as i64, fps as u64).unwrap_or_else(|_| seconds.into())
        } else {
            seconds.into()
        }
    }
    /// まだつないでいないキャンバス。つないだ映像と、ほかの絵に重ねた部品は数えない。
    pub fn unjoined(&self) -> Vec<Id> {
        self.stage_ids()
            .into_iter()
            .filter(|&s| {
                self.cuts(s).is_empty() && !self.layers.iter().any(|l| l.stage_source() == Some(s))
            })
            .collect()
    }
    pub fn joined(&self) -> Option<Id> {
        self.stage_ids()
            .into_iter()
            .find(|&s| !self.cuts(s).is_empty())
    }
    fn cut_lengths(&self, stage: Id) -> Vec<(u64, f64)> {
        let cuts = self.cuts(stage);
        let span = |l: &Layer| l.exposure().map_or(0., |[a, b]| b - a);
        cuts.into_iter().map(|l| (l.id, span(l))).collect()
    }
    /// 間を空けずに並べ直す。映像の長さが中身と同じだった時は、長さも合わせる。
    fn arrange(&mut self, stage: Id, cuts: &[(u64, f64)], before: f64) -> Checked<()> {
        let mut at = 0.;
        let mut shifts = Map::new();
        for &(id, length) in cuts {
            let (start, end) = (self.on_frame(at), self.on_frame(at + length));
            let l = self.layers.iter_mut().find(|l| l.id == id).ok_or(MISSING)?;
            let old = l.exposure().map_or(0., |[a, _]| a);
            shifts.insert(l.uid(), start.seconds() - old);
            l.values.insert("start".into(), Value::Time(start));
            l.values.insert("end".into(), Value::Time(end));
            at += length;
        }
        self.shift_keys(&shifts)?;
        self.stack_in_order(stage, cuts);
        let old = self.stage_duration(stage);
        if at > 0. && (at > old || (old - before).abs() < EDGE) {
            self.item_mut(stage)?
                .values
                .insert("duration".into(), Value::Time(at.into()));
        }
        Ok(())
    }
    /// 場面に付けた動きを、場面と一緒に移す。
    fn shift_keys(&mut self, shifts: &Map<Id, f64>) -> Checked<()> {
        if !shifts.values().any(|d| d.abs() > EDGE) {
            return Ok(());
        }
        let mut keys = self.motion.keys.to_vec();
        for k in &mut keys {
            if let Some(shift) = shifts.get(&k.target).filter(|d| d.abs() > EDGE) {
                let speed = self.motion_factor(k.target, "motion.speed");
                k.time = self.on_frame((k.time.seconds() + shift * speed).max(0.));
            }
        }
        self.motion.keys = Arc::new(keys);
        self.motion.sort();
        // 作品の頭より前に出たキーが重なった時は、場面に近い方を残す。
        Arc::make_mut(&mut self.motion.keys).dedup_by(|next, k| {
            let same = next.addr() == k.addr() && next.time.compare(k.time).is_eq();
            if same {
                std::mem::swap(next, k);
            }
            same
        });
        Ok(())
    }
    /// 後の場面ほど上に重ね、前の場面の上に現れるようにする。
    fn stack_in_order(&mut self, stage: Id, cuts: &[(u64, f64)]) {
        let slots: Vec<usize> = (0..self.layers.len())
            .filter(|&i| cuts.iter().any(|c| c.0 == self.layers[i].id))
            .collect();
        let parent = slots.first().and_then(|&i| self.layers[i].parent);
        if self.layers_in(stage).any(|l| l.clip)
            || slots.iter().any(|&i| self.layers[i].parent != parent)
        {
            return;
        }
        let sorted: Vec<Layer> = cuts
            .iter()
            .filter_map(|c| self.layers.iter().find(|l| l.id == c.0).cloned())
            .collect();
        for (i, l) in slots.into_iter().zip(sorted) {
            self.layers[i] = l;
        }
    }
    /// カットが消えた後の隙間を詰める。
    pub(crate) fn close_gaps(&mut self) -> Checked<()> {
        for stage in self.stage_ids() {
            let cuts = self.cut_lengths(stage);
            let end = self
                .cuts(stage)
                .iter()
                .filter_map(|l| l.exposure())
                .fold(0., |end: f64, [_, b]| end.max(b));
            if (cuts.iter().map(|c| c.1).sum::<f64>() - end).abs() > EDGE {
                self.arrange(stage, &cuts, end)?;
            }
        }
        Ok(())
    }
    /// 元の長さのまま見せていたカットは、元の長さを変えた時に付いていく。
    pub(crate) fn follow_length(&mut self, source: Id, old: f64, new: f64) -> Checked<()> {
        for stage in self.stage_ids() {
            let mut cuts = self.cut_lengths(stage);
            let before = cuts.iter().map(|c| c.1).sum();
            let mut changed = false;
            for (id, length) in &mut cuts {
                let same = self
                    .layers
                    .iter()
                    .any(|l| l.id == *id && l.stage_source() == Some(source));
                if same && (*length - old).abs() < EDGE {
                    *length = new;
                    changed = true;
                }
            }
            if changed {
                self.arrange(stage, &cuts, before)?;
            }
        }
        Ok(())
    }
}
impl Editor {
    /// 描いたキャンバスを、並んだ順に一本へつなぐ。つないだ映像があれば、残りを最後に足す。
    pub fn join_stages(&mut self, selection: Vec<Id>) -> Checked<Id> {
        let mut p = self.project.clone();
        let sources = p.unjoined();
        let first = *sources
            .first()
            .ok_or("つなぐキャンバスを追加してください。")?;
        p.remember_stage(selection);
        let host = match p.joined() {
            Some(host) => host,
            None => {
                let id = p.next_id(Kind::Stage);
                let mut item = Item::new(id, None).with("name", Value::Text(JOINED.into()));
                let last = p.items(Kind::Stage).map(|i| i.order).max().unwrap_or(0);
                item.order = last.saturating_add(1);
                let size = p.stage_size(first);
                item.extra
                    .insert("canvasSize".into(), serde_json::json!(size));
                p.create(item)?;
                id
            }
        };
        let mut cuts = p.cut_lengths(host);
        let before = if cuts.is_empty() {
            p.stage_duration(host)
        } else {
            cuts.iter().map(|c| c.1).sum()
        };
        let (width, height) = p.stage_size(host);
        for source in sources {
            if !p.can_place_stage(host, source) {
                continue;
            }
            let mut l = Layer::screen(p.next, host, p.stage_name(source), Content::Image);
            p.next = p.next.checked_add(1).ok_or(INVALID)?;
            l.extra.insert("sourceStage".into(), source.1.into());
            l.extra.insert("cut".into(), true.into());
            // 大きさの違う絵は、切れない範囲で画面いっぱいにする。
            let (w, h) = p.stage_size(source);
            let fit = (f64::from(width) / f64::from(w)).min(f64::from(height) / f64::from(h));
            l.values
                .insert("width".into(), Value::Number(f64::from(w) * fit));
            l.values
                .insert("height".into(), Value::Number(f64::from(h) * fit));
            l.values.insert("holdLast".into(), Value::Bool(true));
            l.values.insert("start".into(), Value::Time(0f64.into()));
            l.values.insert("end".into(), Value::Time(0f64.into()));
            cuts.push((l.id, p.stage_duration(source)));
            // 上に重ねた題字を隠さないよう、前のカットのすぐ上に入れる。
            let at = p
                .layers
                .iter()
                .rposition(|x| x.stage == host && x.is_cut())
                .map_or(p.layers.len(), |i| i + 1);
            p.layers.insert(at, l);
        }
        p.arrange(host, &cuts, before)?;
        p.visit(host)?;
        self.commit_stage(p)?;
        self.selection = None;
        Ok(host)
    }
    pub fn set_cut_length(&mut self, cut: Id, seconds: f64) -> Checked<()> {
        crate::validate::ensure(seconds.is_finite() && seconds > 0.)?;
        let mut p = self.project.clone();
        let stage = p.layer(cut)?.stage;
        let mut cuts = p.cut_lengths(stage);
        let before = cuts.iter().map(|c| c.1).sum();
        cuts.iter_mut().find(|c| c.0 == cut.1).ok_or(MISSING)?.1 = seconds;
        p.arrange(stage, &cuts, before)?;
        self.commit_stage(p)
    }
    /// カットを、並びの index 番目へ移す。
    pub fn move_cut(&mut self, cut: Id, index: usize) -> Checked<()> {
        let mut p = self.project.clone();
        let stage = p.layer(cut)?.stage;
        let mut cuts = p.cut_lengths(stage);
        let before = cuts.iter().map(|c| c.1).sum();
        let from = cuts.iter().position(|c| c.0 == cut.1).ok_or(MISSING)?;
        let moved = cuts.remove(from);
        cuts.insert(index.min(cuts.len()), moved);
        p.arrange(stage, &cuts, before)?;
        self.commit_stage(p)
    }
    pub fn drop_cut(&mut self, cut: Id) -> Checked<()> {
        let mut p = self.project.clone();
        let stage = p.layer(cut)?.stage;
        let mut cuts = p.cut_lengths(stage);
        crate::validate::ensure(cuts.len() > 1)?;
        let before = cuts.iter().map(|c| c.1).sum();
        cuts.retain(|c| c.0 != cut.1);
        p.layers.retain(|l| l.uid() != cut);
        p.workspace.selected = cuts[0].0;
        p.arrange(stage, &cuts, before)?;
        self.commit_stage(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(e: &Editor, s: Id) -> Vec<(u64, [f64; 2])> {
        let cuts = e.project().cuts(s);
        cuts.iter()
            .map(|l| (l.stage_source().unwrap().1, l.exposure().unwrap()))
            .collect()
    }

    #[test]
    fn canvases_join_into_one_film_and_stay_joined_while_edited() {
        let mut e = Editor::new(Project::new("朝の港".into(), 64, 32).unwrap());
        e.configure_stage("遠景", (64, 32), 2.).unwrap();
        let near = e.add_stage(false, vec![]).unwrap();
        e.configure_stage("船", (64, 32), 3.).unwrap();
        let film = e.join_stages(vec![]).unwrap();
        assert_eq!(e.project().selected_stage(), film);
        assert_eq!(spans(&e, film), [(FIRST.1, [0., 2.]), (near.1, [2., 5.])]);
        assert_eq!(e.project().stage_duration(film), 5.);

        // 二つ目の絵は、自分の頭から動く。
        let p = e.project();
        let second = p.cuts(film)[1];
        let at = |t: f64| p.source_time(second, t.into()).map(|x| x.1.seconds());
        assert_eq!(at(1.9), None);
        assert_eq!(at(2.), Some(0.));
        assert!((at(2. + 7. / 30.).unwrap() - 7. / 30.).abs() < 1e-9);
        assert_eq!(at(5.), None);
        let ids: Vec<_> = p.cuts(film).iter().map(|l| l.uid()).collect();

        e.move_cut(ids[1], 0).unwrap();
        assert_eq!(spans(&e, film), [(near.1, [0., 3.]), (FIRST.1, [3., 5.])]);
        e.set_cut_length(ids[1], 1.).unwrap();
        assert_eq!(spans(&e, film), [(near.1, [0., 1.]), (FIRST.1, [1., 3.])]);
        assert_eq!(e.project().stage_duration(film), 3.);

        // 後から足した絵は最後に付き、縮めていないカットは元の長さに付いていく。
        e.switch_stage(FIRST, vec![]).unwrap();
        e.configure_stage("遠景", (64, 32), 4.).unwrap();
        let last = e.add_stage(false, vec![]).unwrap();
        e.configure_stage("夕日", (64, 32), 1.).unwrap();
        assert_eq!(e.join_stages(vec![]).unwrap(), film);
        let joined = [(near.1, [0., 1.]), (FIRST.1, [1., 5.]), (last.1, [5., 6.])];
        assert_eq!(spans(&e, film), joined);
        assert!(e.join_stages(vec![]).is_err());

        e.switch_stage(FIRST, vec![]).unwrap();
        e.delete_stage().unwrap();
        assert_eq!(spans(&e, film), [(near.1, [0., 1.]), (last.1, [1., 2.])]);
        assert_eq!(e.project().stage_duration(film), 2.);
        e.undo();
        assert_eq!(spans(&e, film), joined);
    }

    #[test]
    fn a_scene_keeps_its_entrance_and_covers_the_one_before_it_after_moving() {
        let mut e = Editor::new(Project::new("朝の港".into(), 64, 32).unwrap());
        e.configure_stage("遠景", (64, 32), 2.).unwrap();
        e.add_stage(false, vec![]).unwrap();
        e.configure_stage("船", (64, 32), 3.).unwrap();
        let film = e.join_stages(vec![]).unwrap();
        let [far, near] = [0, 1].map(|i| e.project().cuts(film)[i].uid());
        for (n, (cut, at, v)) in [
            (far, 0., 0.),
            (far, 1., 255.),
            (near, 2., 0.),
            (near, 2.5, 255.),
        ]
        .into_iter()
        .enumerate()
        {
            let a = cut.at("opacity");
            let key = Key::new(n as u64 + 1, a, f64::into(at), Value::Number(v));
            e.manual(vec![Op::PutKey(key)]).unwrap();
        }
        let shown = |e: &Editor, at: f64| -> Vec<u64> {
            let p = e.project();
            p.layers_in(film)
                .filter(|l| p.source_time(l, at.into()).is_some())
                .map(|l| l.id)
                .collect()
        };
        assert_eq!(shown(&e, 1.9), [far.1]);
        assert_eq!(shown(&e, 2.2), [far.1, near.1]);
        assert_eq!(shown(&e, 2.5), [near.1]);

        // 順番を変えても、動きは場面に付いていき、後の場面が上に来る。
        e.move_cut(near, 0).unwrap();
        let times = |id: Id| -> Vec<f64> {
            let keys = e.project().keys(&id.at("opacity"));
            keys.iter().map(|k| k.time.seconds()).collect()
        };
        assert_eq!(times(near), [0., 0.5]);
        assert_eq!(times(far), [3., 4.]);
        assert_eq!(shown(&e, 3.5), [near.1, far.1]);
        assert_eq!(shown(&e, 4.), [far.1]);
    }
}
