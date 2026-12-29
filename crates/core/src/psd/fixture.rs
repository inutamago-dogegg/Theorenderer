fn word(b: &mut Vec<u8>, x: u16) {
    b.extend(x.to_be_bytes())
}
fn num(b: &mut Vec<u8>, x: u32) {
    b.extend(x.to_be_bytes())
}
fn block(b: &mut Vec<u8>, v: &[u8]) {
    num(b, v.len() as u32);
    b.extend(v)
}
fn tag(b: &mut Vec<u8>, key: &[u8], v: &[u8]) {
    b.extend(b"8BIM");
    b.extend(key);
    block(b, v)
}
pub fn sample(mode: u16, red: u8, zip: impl Fn(u8) -> Vec<u8>) -> Vec<u8> {
    masked(mode, red, zip, 0, false)
}

pub fn masked(
    mode: u16,
    red: u8,
    zip: impl Fn(u8) -> Vec<u8>,
    offset: u8,
    relative: bool,
) -> Vec<u8> {
    let mut b = b"8BPS".to_vec();
    word(&mut b, 1);
    b.extend([0; 6]);
    word(&mut b, 3);
    let size = 1 + u32::from(offset);
    num(&mut b, size);
    num(&mut b, size);
    word(&mut b, 8);
    word(&mut b, 3);
    num(&mut b, 0);
    num(&mut b, 0);
    let mut info = vec![0, 4];
    let mut data = vec![];
    for (i, section) in [3u32, 0, 0, 1].into_iter().enumerate() {
        let side = u32::from(section == 0);
        let start = side * u32::from(offset);
        for v in [start, start, start + side, start + side] {
            num(&mut info, v)
        }
        let channels: &[(i16, u8)] = match i {
            1 => &[(0, 0), (1, 0), (2, 255), (-1, 255)],
            2 => &[(0, red), (1, 0), (2, 0), (-1, 255), (-2, 128)],
            _ => &[],
        };
        word(&mut info, channels.len() as u16);
        for &(id, value) in channels {
            let mut c = mode.to_be_bytes().to_vec();
            match mode {
                0 => c.push(value),
                1 => c.extend([0, 2, 0, value]),
                _ => c.extend(zip(value)),
            }
            word(&mut info, id as u16);
            num(&mut info, c.len() as u32);
            data.extend(c)
        }
        info.extend(b"8BIMnorm");
        info.extend([255, u8::from(i == 2), 0, 0]);
        let mut e = vec![];
        if i == 2 {
            let mut mask = vec![0; 20];
            let origin = if relative { 0 } else { offset };
            mask[3] = origin;
            mask[7] = origin;
            mask[11] = origin + 1;
            mask[15] = origin + 1;
            mask[17] = u8::from(relative);
            block(&mut e, &mask)
        } else {
            num(&mut e, 0)
        }
        e.extend([0; 8]);
        tag(&mut e, b"lyid", &(i as u32 + 1).to_be_bytes());
        if section != 0 {
            tag(&mut e, b"lsct", &section.to_be_bytes())
        }
        if i == 2 {
            let mut name = vec![0, 0, 0, 2];
            for v in "夕空".encode_utf16() {
                word(&mut name, v)
            }
            tag(&mut e, b"luni", &name);
            tag(&mut e, b"iOpa", &[128, 0, 0, 0]);
        }
        block(&mut info, &e)
    }
    info.extend(data);
    if info.len() % 2 != 0 {
        info.push(0)
    }
    let mut outer = vec![];
    block(&mut outer, &info);
    num(&mut outer, 0);
    block(&mut b, &outer);
    word(&mut b, 0);
    for value in [64, 0, 191] {
        b.extend(std::iter::repeat_n(0, (size * size - 1) as usize));
        b.push(value);
    }
    b
}
