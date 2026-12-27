use super::*;
use std::f64::consts::TAU;
use theo_core::FIRST;

#[derive(Default)]
struct Art(Vec<Line>);
impl Art {
    fn polygon(&mut self, points: impl IntoIterator<Item = XY>, rgb: u32) {
        let color = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255];
        self.0.push(Line {
            id: self.0.len() as u64 + 1,
            points: points.into_iter().map(|p| geo::point(p, 0.5)).collect(),
            closed: true,
            style: Default::default(),
            fill: Some(color),
            ink: Ink {
                version: 1,
                tip: "round".into(),
                color,
                image: None,
                spacing: 1.,
                pressure: vec![],
                mix: 0.,
                scatter: 0.,
                seed: 0,
            },
        });
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: u32) {
        self.polygon([[x, y], [x + w, y], [x + w, y + h], [x, y + h]], c)
    }
    fn disc(&mut self, x: f64, y: f64, r: f64, c: u32) {
        self.polygon(
            (0..48).map(|i| {
                let a = i as f64 * TAU / 48.;
                [x + r * a.cos(), y + r * a.sin()]
            }),
            c,
        )
    }
    fn gradient(&mut self, y: f64, h: f64, a: [u8; 3], b: [u8; 3]) {
        for i in 0..64 {
            let t = i as f64 / 63.;
            let c = (0..3).fold(0, |v, j| {
                (v << 8) + (a[j] as f64 * (1. - t) + b[j] as f64 * t) as u32
            });
            self.rect(0., y + h * t * 63. / 64., 1280., h / 64. + 0.5, c)
        }
    }
    fn layer(&mut self, ops: &mut Vec<Op>, name: &str, role: &str) {
        let i = ops.len() + 1;
        let mut l = Layer::screen(
            i as u64 + 1,
            FIRST,
            name.into(),
            Content::Vector(std::mem::take(&mut self.0)),
        );
        if !role.is_empty() {
            l.values
                .insert("mechanism".into(), Value::Text(role.into()));
            l.values.insert("opening".into(), Value::Number(38.));
        }
        ops.push(Op::Layer(Box::new(l), i))
    }
}
pub(super) fn build(name: &str) -> Result<Project, String> {
    let mut e = Editor::new(Project::new(name.into(), 1280, 720)?);
    let mut ops = vec![];
    let mut a = Art::default();
    a.gradient(0., 450., [96, 175, 203], [255, 241, 196]);
    a.disc(829., 137., 63., 0xfffad7);
    for (x, y) in [(80., 138.), (885., 190.), (400., 72.)] {
        a.polygon(
            [
                [x, y],
                [x + 46., y - 6.],
                [x + 78., y - 28.],
                [x + 117., y - 25.],
                [x + 146., y - 9.],
                [x + 240., y],
                [x + 158., y + 5.],
            ],
            0xfff5dc,
        )
    }
    for (j, c) in [0xa4c4c4, 0x719fa4, 0x427d88].into_iter().enumerate() {
        a.polygon(
            (0..=32)
                .map(|i| {
                    let t = i as f64;
                    [
                        40. * t,
                        325. + j as f64 * 50.
                            + (t * 0.57 + j as f64).sin() * 40.
                            + (t * 1.9).cos() * 16.,
                    ]
                })
                .chain([[1280., 450.], [0., 450.]]),
            c,
        )
    }
    a.layer(&mut ops, "空と遠山", "");
    a.gradient(450., 270., [101, 198, 187], [16, 86, 115]);
    for i in 0..178 {
        let x = (i * 731 % 1300) as f64;
        a.rect(
            x,
            455. + (i * i * 7 % 265) as f64,
            8. + (i % 47) as f64,
            1. + (i % 3) as f64,
            if (x - 829.).abs() < 100. {
                0xffefac
            } else {
                0x85d1ce
            },
        )
    }
    for x in [500., 852.] {
        for (dy, inset) in [(5., 0.), (14., 9.), (23., 4.), (36., 18.)] {
            a.rect(x + inset, 511. + dy, 68. - inset * 2., 4., 0x88c5af);
        }
    }
    for (y, w) in [(600., 109.), (607., 84.), (616., 49.)] {
        a.rect(257. - w / 2., y, w, 4., 0x18546a);
    }
    a.layer(&mut ops, "水面", "");
    for side in [false, true] {
        let map = |x: f64| if side { 1280. - x } else { x };
        a.polygon(
            [
                [map(0.), 180.],
                [map(250.), 290.],
                [map(410.), 505.],
                [map(0.), 538.],
            ],
            0x315467,
        );
        for i in 0..9 {
            let x = map(22. + i as f64 * 37.);
            let y = 205. + i as f64 * 15. - (i * 43 % 77) as f64;
            a.rect(
                x - 23.,
                y,
                46.,
                450. - y,
                if i % 2 == 0 { 0xe9a767 } else { 0xffdda0 },
            );
            a.polygon([[x - 30., y], [x, y - 26.], [x + 30., y]], 0xa5513f);
            a.rect(x + 10., y, 13., 450. - y, 0xca8056);
            a.rect(x - 23., y, 46., 5., 0xb96a46);
            for row in 1..4 {
                let top = y + 13. + 40. * row as f64;
                if top < 420. {
                    a.rect(x - 14., top, 9., 18., 0x47606a);
                    a.rect(x - 2., top, 9., 18., 0x47606a);
                    a.rect(x - 18., top + 18., 29., 4., 0xffedbf);
                }
            }
            for j in 0..3 {
                a.rect(x - 16. + j as f64 * 12., y + 13., 6., 16., 0x315467)
            }
        }
    }
    for x in [196., 364., 887., 1055.] {
        a.polygon(
            [
                [x, 325.],
                [x + 170., 325.],
                [x + 170., 491.],
                [x + 147., 491.],
            ]
            .into_iter()
            .chain((0..=24).map(|i| {
                let t = i as f64 * TAU / 48.;
                [x + 84. + 63. * t.cos(), 424. - 63. * t.sin()]
            }))
            .chain([[x + 21., 491.], [x, 491.]]),
            0xe6bd87,
        );
        a.rect(x, 309., 170., 18., 0xfff0c3);
        a.rect(x, 327., 170., 8., 0xa76548);
    }
    a.layer(&mut ops, "街並みと石橋", "");
    a.rect(540., 351., 334., 155., 0x183e49);
    for i in 0..13 {
        a.rect(544. + i as f64 * 25., 355., 20., 146., 0x387579)
    }
    for y in [366., 481.] {
        a.rect(540., y, 334., 15., 0xd59b55);
        a.rect(540., y, 334., 3., 0xffdc8d);
        for x in [585., 625., 787., 827.] {
            a.disc(x, y + 8., 4., 0x724735);
        }
    }
    a.layer(&mut ops, "水門の扉", "gate");
    for x in [500., 852.] {
        a.rect(x, 201., 68., 310., 0xffdda0);
        a.rect(x + 47., 201., 21., 310., 0xb46a48);
        a.rect(x - 6., 192., 80., 19., 0xffefbc)
    }
    a.rect(550., 259., 314., 14., 0x4e3d36);
    a.layer(&mut ops, "支柱", "");
    for i in 0..12 {
        let (s, c) = (i as f64 * TAU / 12.).sin_cos();
        let rot = |[x, y]: XY| [706. + x * c - y * s, 266. + x * s + y * c];
        a.polygon(
            [[-7., -62.], [7., -62.], [7., -34.], [-7., -34.]].map(rot),
            0x955137,
        );
        a.polygon(
            [[-3., -53.], [3., -53.], [3., 0.], [-3., 0.]].map(rot),
            0xe7a444,
        );
    }
    for i in 0..48 {
        let ring = |k: f64, r: f64| {
            let t = k * TAU / 48.;
            [706. + r * t.cos(), 266. + r * t.sin()]
        };
        let t = i as f64;
        a.polygon(
            [
                ring(t, 42.),
                ring(t, 54.),
                ring(t + 1., 54.),
                ring(t + 1., 42.),
            ],
            0xc46b36,
        )
    }
    a.disc(706., 266., 21., 0xffe298);
    a.disc(706., 266., 10., 0x663e38);
    a.layer(&mut ops, "歯車", "wheel");
    a.polygon(
        [[174., 572.], [341., 572.], [312., 596.], [199., 596.]],
        0x763933,
    );
    a.rect(173., 569., 168., 7., 0xefad5c);
    a.rect(250., 411., 5., 160., 0x483432);
    a.polygon([[245., 426.], [245., 560.], [179., 560.]], 0xfff5cf);
    a.polygon([[261., 443.], [261., 560.], [330., 560.]], 0xe57749);
    a.layer(&mut ops, "帆船", "");
    e.manual(ops)?;
    e.workspace().selected = 5;
    Ok(e.project().clone())
}
