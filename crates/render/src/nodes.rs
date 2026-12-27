use super::*;

// 書き出しは行末の詰め物がない。行幅が揃わない場合だけ一行ずつ写す。
pub(super) fn copy_frame(enc: &mut CommandEncoder, result: &Buffer, tex: &Texture, stride: u32) {
    let width = tex.width();
    let height = tex.height();
    let rows = if stride.is_multiple_of(64) { height } else { 1 };
    for y in (0..height).step_by(rows as usize) {
        let mut dst = tex.as_image_copy();
        dst.origin.y = y;
        enc.copy_buffer_to_texture(
            TexelCopyBufferInfo {
                buffer: result,
                layout: TexelCopyBufferLayout {
                    offset: u64::from(y) * u64::from(stride) * 4,
                    bytes_per_row: (rows > 1).then_some(stride * 4),
                    ..Default::default()
                },
            },
            dst,
            Extent3d {
                width,
                height: rows,
                depth_or_array_layers: 1,
            },
        );
    }
}
