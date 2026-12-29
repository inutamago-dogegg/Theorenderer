use super::*;

pub(super) const STRIDE: u64 = 176;
pub(super) fn limits(d: &Device) -> (usize, bool) {
    let l = d.limits();
    let compute = l.max_storage_buffers_per_shader_stage > 0
        && l.max_storage_buffer_binding_size >= STRIDE
        && l.max_compute_workgroups_per_dimension > 0
        && l.max_compute_invocations_per_workgroup >= 64
        && l.max_compute_workgroup_size_x >= 64;
    let mut count = l.max_buffer_size / STRIDE;
    if compute {
        count = count
            .min(l.max_storage_buffer_binding_size / STRIDE)
            .min(u64::from(l.max_compute_workgroups_per_dimension) * 64);
    }
    (count.clamp(1, 65536) as usize, compute)
}

pub(super) struct Instances {
    pub(super) rows: Vec<[f32; 44]>,
    pub(super) buffer: Buffer,
    motion: Option<(Buffer, BindGroup, Vec3)>,
    pub(super) pending: bool,
}

impl Instances {
    pub(super) fn new(d: &Device, n: usize, compute: bool) -> Self {
        let mut usage = BufferUsages::VERTEX | BufferUsages::COPY_DST;
        if compute && n > 1 {
            usage |= BufferUsages::STORAGE;
        }
        Self {
            rows: vec![[0.; 44]; n],
            buffer: d.create_buffer(&BufferDescriptor {
                label: None,
                size: n as u64 * STRIDE,
                usage,
                mapped_at_creation: false,
            }),
            motion: None,
            pending: false,
        }
    }

    pub(super) fn update(
        &mut self,
        painter: &Painter,
        enc: &mut CommandEncoder,
        group: &[(&Part, u128)],
    ) -> usize {
        let d = &painter.d;
        let q = &painter.q;
        // 丸めまで同じ位置に戻せる組だけ、共通の平行移動を送る。
        let first = group[0].0;
        let delta = (first.world.w_axis - first.local.w_axis).truncate();
        let shared = self.buffer.usage().contains(BufferUsages::STORAGE)
            && delta.is_finite()
            && group.iter().all(|(p, _)| {
                p.world.w_axis.w == 1.
                    && p.local.w_axis.truncate() + delta == p.world.w_axis.truncate()
            });
        let reset = shared != self.motion.is_some();
        let mut start = group.len();
        let mut end = 0;
        for (j, ((p, _), row)) in group.iter().zip(&mut self.rows).enumerate() {
            let mut world = p.world;
            if shared {
                world.w_axis = p.local.w_axis;
            }
            let m = world.to_cols_array();
            let glow = p.glow.extend(p.flat as u8 as f32).to_array();
            if !reset
                && row[..16] == m
                && row[28..32] == p.color.to_array()
                && row[32..36] == p.surface.to_array()
                && row[36..40] == p.uv.to_array()
                && row[40..] == glow
            {
                continue;
            }
            start = start.min(j);
            end = j + 1;
            if reset || row[..12] != m[..12] || row[15] != m[15] {
                row[16..28].copy_from_slice(&p.world.inverse().transpose().to_cols_array()[..12]);
            }
            row[..16].copy_from_slice(&m);
            if shared {
                row[19] = m[12];
                row[23] = m[13];
                row[27] = m[14];
            }
            row[28..32].copy_from_slice(&p.color.to_array());
            row[32..36].copy_from_slice(&p.surface.to_array());
            row[36..40].copy_from_slice(&p.uv.to_array());
            row[40..].copy_from_slice(&glow);
        }
        let mut bytes = 0;
        if start < end {
            let slice = bytemuck::cast_slice(self.rows[start..end].as_flattened());
            q.write_buffer(&self.buffer, start as u64 * STRIDE, slice);
            bytes += slice.len();
        }
        if !shared {
            self.motion = None;
            return bytes;
        }
        let pipeline = painter.translate.get_or_init(|| {
            d.create_compute_pipeline(&ComputePipelineDescriptor {
                label: None,
                layout: None,
                module: &d.create_shader_module(include_wgsl!("../translate.wgsl")),
                entry_point: Some("translate"),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let (uniform, bind, last) = self.motion.get_or_insert_with(|| {
            let b = d.create_buffer(&BufferDescriptor {
                label: None,
                size: 16,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry {
                        binding: 0,
                        resource: self.buffer.as_entire_binding(),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: b.as_entire_binding(),
                    },
                ],
            });
            (b, bind, Vec3::NAN)
        });
        if start < end || delta != *last || self.pending {
            if delta != *last {
                let values = delta.extend(0.).to_array();
                let slice = bytemuck::cast_slice(&values);
                q.write_buffer(uniform, 0, slice);
                bytes += slice.len();
                *last = delta;
            }
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &*bind, &[]);
            pass.dispatch_workgroups((group.len() as u32).div_ceil(64), 1, 1);
            self.pending = true;
        }
        bytes
    }
}
