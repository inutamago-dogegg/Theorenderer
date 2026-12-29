use super::*;
pub(super) const MAP: u32 = 2048;
const LIGHTS: usize = 32;
const LAYERS: usize = 65;
impl Part {
    pub(super) fn extent(&self, m: Mat4) -> (Vec4, Vec4) {
        let m = m * self.world;
        let (lo, hi) = self.bounds;
        let e = (hi - lo) * 0.5;
        let c = m * ((lo + hi) * 0.5).extend(1.);
        let r = m.x_axis.abs() * e.x + m.y_axis.abs() * e.y + m.z_axis.abs() * e.z;
        (c - r, c + r)
    }
    pub(super) fn visible(&self, m: Mat4) -> bool {
        let (a, b) = self.extent(m);
        b.x >= -b.w && b.y >= -b.w && b.z >= 0. && a.x <= b.w && a.y <= b.w && a.z <= b.w
    }
}
fn looking(pos: Vec3, dir: Vec3) -> Mat4 {
    Mat4::look_to_rh(pos, dir, if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y })
}
impl Scene {
    pub(super) fn lighting(&self) -> Result<(Vec<f32>, Vec<Mat4>)> {
        if self.lights.len() > LIGHTS {
            return Err(Error::other("光は32個までです"));
        }
        let camera = self.view.inverse();
        let eye = camera.w_axis;
        let vp = self.projection * self.view;
        let mut data = vp.to_cols_array().to_vec();
        data.extend(vp.inverse().to_cols_array());
        for v in [
            eye,
            self.ambient.extend(self.fog),
            self.horizon.extend(1.),
            self.top.extend(1.),
            Vec4::new(
                self.lights.len() as f32,
                self.tone as u8 as f32,
                self.illustrated as u8 as f32,
                0.,
            ),
        ] {
            data.extend(v.to_array())
        }
        // 第0面はカメラからの深度。近接する面の遮蔽だけに使う。
        let mut maps = vec![vp];
        let mut bias = vec![0.; 4];
        for l in &self.lights {
            let mut first = -1.;
            if self.shadow && l.shadow {
                first = maps.len() as f32;
                if l.kind == 0 {
                    let view = looking(Vec3::ZERO, -l.dir);
                    let (lo, hi) = self
                        .parts
                        .iter()
                        .map(|(_, p)| p.extent(view))
                        .fold((Vec4::splat(-0.1), Vec4::splat(0.1)), |(a, b), (c, d)| {
                            (a.min(c), b.max(d))
                        });
                    let depth = hi.z - lo.z + 2.;
                    let center =
                        view.transform_point3(camera.transform_point3(Vec3::new(0., 0., -10.)));
                    let radius = ((hi.x - lo.x).max(hi.y - lo.y) * 0.22).clamp(1., 9.);
                    for (a, b) in [
                        (center - radius, center + radius),
                        (lo.truncate() - 0.2, hi.truncate() + 0.2),
                    ] {
                        let unit = (b.x - a.x).max(b.y - a.y) / MAP as f32;
                        maps.push(
                            Mat4::orthographic_rh(a.x, b.x, a.y, b.y, -hi.z - 1., -lo.z + 1.)
                                * view,
                        );
                        bias.extend([unit, unit / depth, 0., 0.]);
                    }
                } else {
                    let dirs = if l.kind == 1 {
                        vec![Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z]
                    } else {
                        vec![-l.dir]
                    };
                    let angle = if l.kind == 1 { 1.58 } else { 2. * l.cone };
                    for dir in dirs {
                        maps.push(
                            Mat4::perspective_rh(angle, 1., 0.005, l.range) * looking(l.pos, dir),
                        );
                        bias.extend([l.range * 0.4 / MAP as f32, 0.000003, 0., 0.]);
                    }
                }
            }
            for v in [
                l.dir.extend(l.kind as f32),
                l.pos.extend(l.range),
                l.power.extend(first),
                Vec4::new(l.cone.cos(), (l.cone * 0.8).cos(), l.soft, 0.),
            ] {
                data.extend(v.to_array())
            }
        }
        if maps.len() > LAYERS {
            return Err(Error::other("影の地図が64面を超えました"));
        }
        let start = 52 + 16 * LIGHTS;
        data.resize(start, 0.);
        for m in &maps {
            data.extend(m.to_cols_array())
        }
        data.resize(start + 16 * LAYERS, 0.);
        data.extend(bias);
        data.resize(start + 20 * LAYERS, 0.);
        if let Some((id, dark, bright)) = self.window
            && let Some((_, part)) = self.parts.iter().find(|(o, _)| *o == id)
        {
            let inv = (part.world * Mat4::from_rotation_z(0.1)).inverse();
            data.extend(inv.to_cols_array());
            data.extend(dark.to_array());
            data.extend(bright.to_array());
        } else {
            data.extend([0.; 24]);
        }
        data.extend(self.environment.as_ref().map_or([0.; 4], |env| {
            [
                1.,
                env.rotation,
                env.brightness,
                env.pixels.width().max(env.pixels.height()).ilog2() as f32,
            ]
        }));
        Ok((data, maps))
    }
}
