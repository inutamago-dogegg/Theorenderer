use super::*;
use std::io::Write;
#[path = "fixture.rs"]
mod fixture;
fn sample(mode: u16) -> Vec<u8> {
    fixture::sample(mode, 255, |value| {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&[value]).unwrap();
        z.finish().unwrap()
    })
}

#[test]
fn offset_layer_keeps_its_mask_in_both_coordinate_systems() {
    for relative in [false, true] {
        let bytes = fixture::masked(0, 255, |_| unreachable!(), 1, relative);
        let doc = decode(&bytes, Arc::default()).unwrap();
        let top = &doc.layers[1];
        assert_eq!(top.origin, [1, 1]);
        assert_eq!(top.rgba, [255, 0, 0, 64]);
    }
}

#[test]
fn clipped_masked_layers_match_saved_composite() {
    for mode in 0..=3 {
        let b = sample(mode);
        let doc = decode(&b, Arc::default()).unwrap();
        assert_eq!(doc.layers.len(), 3);
        let [base, top, folder] = &doc.layers[..] else {
            unreachable!()
        };
        assert!(folder.folder && top.clip && base.parent == Some(2) && top.parent == Some(2));
        assert_eq!(top.name, "夕空");
        assert_eq!(top.number, Some(3));
        let a = top.rgba[3] as u32;
        for (i, &expected) in b[b.len() - 3..].iter().enumerate() {
            let got =
                ((top.rgba[i] as u32 * a + base.rgba[i] as u32 * (255 - a) + 127) / 255) as u8;
            assert!(got.abs_diff(expected) <= 1);
        }
    }
}
#[test]
fn broken_or_oversized_picture_is_rejected() {
    let mut b = sample(2);
    for n in [0, 3, 20, 40, b.len() - 8, b.len() - 1] {
        assert!(decode(&b[..n], Arc::default()).is_err())
    }
    b[14..18].fill(255);
    assert!(decode(&b, Arc::default()).is_err());
}

#[test]
fn grayscale_16_and_flat_rgb_keep_their_brightness() {
    for (mode, depth, channels, raw, expected) in [
        (1u16, 16u16, 1u16, vec![128, 128], [128, 128, 128, 255]),
        (3, 16, 3, vec![255, 255, 128, 128, 0, 0], [255, 128, 0, 255]),
        (4, 8, 4, vec![255, 0, 0, 255], [255, 0, 0, 255]),
        (9, 8, 3, vec![255, 128, 128], [255, 255, 255, 255]),
        (
            3,
            32,
            3,
            vec![63, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [255, 0, 0, 255],
        ),
    ] {
        let mut b = b"8BPS".to_vec();
        b.extend(2u16.to_be_bytes());
        b.extend([0; 6]);
        b.extend(channels.to_be_bytes());
        b.extend(1u32.to_be_bytes());
        b.extend(1u32.to_be_bytes());
        b.extend(depth.to_be_bytes());
        b.extend(mode.to_be_bytes());
        b.extend([0; 18]);
        b.extend(raw);
        let d = decode(&b, Arc::default()).unwrap();
        assert!(d.flattened);
        assert_eq!(d.layers[0].rgba, expected);
    }
}
