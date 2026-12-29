//! PSD の層を下から順に読む。
mod bytes;
mod project;
pub use project::Prepared;
#[cfg(test)]
mod tests;
use crate::Blend;
use bytes::Bytes;
use std::{
    io::Read,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
pub type Result<T> = std::result::Result<T, &'static str>;
const BAD: &str = "PSD のデータが欠けているか、形式が正しくありません。";
const LIMIT: &str = "絵の大きさかレイヤーの数を減らしてください。";
const MAX: usize = 256 * 1024 * 1024;
#[derive(Clone, Copy, Default)]
struct Rect {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
}
struct Format {
    big: bool,
    depth: usize,
    mode: usize,
    stop: Arc<AtomicBool>,
}
impl Format {
    fn check(&self) -> Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            Err("読み込みをやめました。")
        } else {
            Ok(())
        }
    }
    fn colors(&self) -> usize {
        match self.mode {
            1 => 1,
            4 => 4,
            _ => 3,
        }
    }
}
pub struct Job {
    stop: Arc<AtomicBool>,
    pub worker: thread::JoinHandle<Result<Document>>,
}
impl Job {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}
pub fn start(path: PathBuf) -> std::io::Result<Job> {
    let stop = Arc::<AtomicBool>::default();
    let flag = stop.clone();
    let worker = thread::Builder::new().spawn(move || read(path, flag))?;
    Ok(Job { stop, worker })
}
pub fn read(path: PathBuf, flag: Arc<AtomicBool>) -> Result<Document> {
    let mut file = std::fs::File::open(path).map_err(|_| "PSD を開けません。")?;
    let mut data = Vec::new();
    let mut buf = [0; 65536];
    loop {
        if flag.load(Ordering::Relaxed) {
            return Err("読み込みをやめました。");
        }
        let n = file.read(&mut buf).map_err(|_| BAD)?;
        if n == 0 {
            break;
        }
        if data.len() + n > MAX {
            return Err(LIMIT);
        }
        data.extend_from_slice(&buf[..n]);
    }
    decode(&data, flag)
}
#[derive(Clone)]
pub struct Document {
    stop: Arc<AtomicBool>,
    pub size: [usize; 2],
    pub layers: Vec<Part>,
    pub baked: Vec<(String, &'static str)>,
    pub substitutions: Vec<(String, [u8; 4], Blend)>,
    pub flattened: bool,
    pub embedded_profile: bool,
    pub approximate_color: bool,
}
#[derive(Default, Clone)]
pub struct Part {
    pub marks: Vec<String>,
    pub number: Option<u32>,
    pub name: String,
    pub origin: [i32; 2],
    pub size: [usize; 2],
    pub visible: bool,
    pub opacity: u8,
    pub fill: u8,
    pub blend: Blend,
    pub clip: bool,
    pub folder: bool,
    pub parent: Option<usize>,
    pub rgba: Vec<u8>,
}
#[derive(Default)]
struct Record {
    part: Part,
    rect: Rect,
    channels: Vec<(i16, usize)>,
    mask: Option<(Rect, u8, u8)>,
    section: usize,
    key: [u8; 4],
    kinds: Vec<&'static str>,
}
fn record(r: &mut Bytes, f: &Format) -> Result<Record> {
    let rect = r.rect()?;
    let n = r.word()?;
    if n > 56 {
        return Err(LIMIT);
    }
    let mut a = Record {
        rect,
        ..Default::default()
    };
    for _ in 0..n {
        a.channels.push((r.word()? as i16, r.size(f.big)?))
    }
    if r.take(4)? != b"8BIM" {
        return Err(BAD);
    }
    a.key = r.key()?;
    let p = &mut a.part;
    p.origin = [rect.x, rect.y];
    p.size = [rect.w, rect.h];
    p.fill = 255;
    p.opacity = r.byte()?;
    p.clip = r.byte()? != 0;
    p.visible = r.byte()? & 2 == 0;
    r.byte()?;
    let mut e = r.block(false)?;
    let mut m = e.block(false)?;
    if !m.0.is_empty() {
        a.mask = Some((m.rect()?, m.byte()?, m.byte()?))
    }
    e.block(false)?;
    let n = e.byte()? as usize;
    p.name = String::from_utf8_lossy(e.take(n)?).into_owned();
    e.take(3 - n % 4)?;
    while e.0.len() >= 12 {
        let sig = e.key()?;
        let tag = e.key()?;
        let mut v = e.block(sig == *b"8B64" || f.big && wide(tag))?;
        let kind = match &tag {
            b"luni" => {
                let n = v.num()?;
                if n > 4096 {
                    return Err(LIMIT);
                }
                p.name = String::from_utf16_lossy(
                    &v.take(n * 2)?
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|p| u16::from_be_bytes([p[0], p[1]]))
                        .collect::<Vec<_>>(),
                )
                .trim_end_matches('\0')
                .to_owned();
                continue;
            }
            b"lyid" => {
                p.number = Some(v.num()? as u32);
                continue;
            }
            b"iOpa" => {
                p.fill = v.byte()?;
                continue;
            }
            b"lsct" | b"lsdk" => {
                a.section = v.num()?;
                p.folder = matches!(a.section, 1 | 2);
                if v.0.len() >= 8 {
                    v.take(4)?;
                    a.key = v.key()?
                }
                continue;
            }
            b"TySh" | b"tySh" => "文字",
            b"SoLd" | b"SoLE" | b"PlLd" | b"plLd" => "スマートオブジェクト",
            b"lrFX" | b"lfx2" | b"lmfx" => {
                let mut found = false;
                for (tag, name) in [
                    (b"DrSh", "ドロップシャドウ"),
                    (b"dsdw", "ドロップシャドウ"),
                    (b"IrSh", "シャドウ（内側）"),
                    (b"isdw", "シャドウ（内側）"),
                    (b"OrGl", "光彩（外側）"),
                    (b"IrGl", "光彩（内側）"),
                    (b"FrFX", "境界線"),
                    (b"GrFl", "グラデーションオーバーレイ"),
                    (b"SoFi", "カラーオーバーレイ"),
                    (b"ebbl", "ベベルとエンボス"),
                ] {
                    if v.0.windows(4).any(|s| s == tag) {
                        found = true;
                        if !a.kinds.contains(&name) {
                            a.kinds.push(name);
                        }
                    }
                }
                if found {
                    continue;
                }
                "効果"
            }
            b"vmsk" | b"vsms" => "ベクトルマスク",
            b"levl" | b"curv" | b"brit" | b"expA" | b"vibA" | b"hue2" | b"hue " | b"blnc"
            | b"blwh" | b"phfl" | b"mixr" | b"clrL" | b"nvrt" | b"post" | b"thrs" | b"grdm"
            | b"selc" => "調整",
            _ => continue,
        };
        if !a.kinds.contains(&kind) {
            a.kinds.push(kind)
        }
    }
    Ok(a)
}
fn wide(k: [u8; 4]) -> bool {
    matches!(
        &k,
        b"LMsk"
            | b"Lr16"
            | b"Lr32"
            | b"Layr"
            | b"Mt16"
            | b"Mt32"
            | b"Mtrn"
            | b"Alph"
            | b"FMsk"
            | b"lnk2"
            | b"FEid"
            | b"FXid"
            | b"PxSD"
    )
}
fn replacement(k: [u8; 4], target: Blend) -> String {
    let name = match &k {
        b"dark" => "比較（暗）",
        b"idiv" => "焼き込みカラー",
        b"lbrn" => "焼き込み（リニア）",
        b"dkCl" => "カラー比較（暗）",
        b"lite" => "比較（明）",
        b"div " => "覆い焼きカラー",
        b"lgCl" => "カラー比較（明）",
        b"sLit" => "ソフトライト",
        b"hLit" => "ハードライト",
        b"vLit" => "ビビッドライト",
        b"lLit" => "リニアライト",
        b"pLit" => "ピンライト",
        b"hMix" => "ハードミックス",
        b"pass" => "通過",
        b"diss" => "ディザ合成",
        b"diff" => "差の絶対値",
        b"smud" => "除外",
        b"fsub" => "減算",
        b"fdiv" => "除算",
        b"hue " => "色相",
        b"sat " => "彩度",
        b"colr" => "カラー",
        b"lum " => "輝度",
        _ => std::str::from_utf8(&k).unwrap_or("合成"),
    };
    let to = match target {
        Blend::Normal => "通常",
        Blend::Add => "加算",
        Blend::Multiply => "乗算",
        Blend::Screen => "スクリーン",
        Blend::Overlay => "オーバーレイ",
    };
    format!("{name} → {to}")
}
fn blend(k: [u8; 4]) -> (Blend, bool) {
    use Blend::*;
    match &k {
        b"norm" => (Normal, false),
        b"mul " => (Multiply, false),
        b"scrn" => (Screen, false),
        b"over" => (Overlay, false),
        b"lddg" => (Add, false),
        b"dark" | b"idiv" | b"lbrn" | b"dkCl" => (Multiply, true),
        b"lite" | b"div " | b"lgCl" => (Screen, true),
        b"sLit" | b"hLit" | b"vLit" | b"lLit" | b"pLit" | b"hMix" => (Overlay, true),
        _ => (Normal, true),
    }
}
fn pixel(f: &Format, p: &[Vec<u8>], i: usize) -> [u8; 3] {
    let x = |n: usize| p[n][i];
    match f.mode {
        1 => [x(0); 3],
        4 => [0, 1, 2].map(|n| ((x(n) as u16 * x(3) as u16 + 127) / 255) as u8),
        9 => {
            let y = (x(0) as f64 * 100. / 255. + 16.) / 116.;
            let inv = |t: f64| {
                if t > 6. / 29. {
                    t.powi(3)
                } else {
                    (t - 16. / 116.) * 108. / 841.
                }
            };
            let [a, b, c] = [
                0.96422 * inv(y + (x(1) as f64 - 128.) / 500.),
                inv(y),
                0.82521 * inv(y - (x(2) as f64 - 128.) / 200.),
            ];
            [
                3.133856 * a - 1.616867 * b - 0.490615 * c,
                -0.978768 * a + 1.916142 * b + 0.033454 * c,
                0.071945 * a - 0.228991 * b + 1.405243 * c,
            ]
            .map(gamma)
        }
        _ if f.depth == 32 => [0, 1, 2].map(|n| gamma(x(n) as f64 / 255.)),
        _ => [x(0), x(1), x(2)],
    }
}
fn gamma(t: f64) -> u8 {
    ((if t <= 0.0031308 {
        12.92 * t
    } else {
        1.055 * t.powf(1. / 2.4) - 0.055
    }) * 255.)
        .round() as u8
}
fn decode(data: &[u8], stop: Arc<AtomicBool>) -> Result<Document> {
    let mut r = Bytes(data);
    if r.take(4)? != b"8BPS" {
        return Err(BAD);
    }
    let big = match r.word()? {
        1 => false,
        2 => true,
        _ => return Err(BAD),
    };
    r.take(6)?;
    let count = r.word()?;
    let h = r.num()?;
    let w = r.num()?;
    if w == 0 || h == 0 || w > 65536 || h > 65536 || w as u64 * h as u64 > 32_000_000 {
        return Err(LIMIT);
    }
    let canvas = Rect {
        w,
        h,
        ..Default::default()
    };
    let f = Format {
        big,
        depth: r.word()?,
        mode: r.word()?,
        stop,
    };
    if !matches!(f.depth, 8 | 16 | 32)
        || !matches!(f.mode, 1 | 3 | 4 | 9)
        || !(f.colors()..=56).contains(&count)
    {
        return Err("この色形式の PSD は読めません。");
    }
    let mut d = Document {
        stop: f.stop.clone(),
        size: [w, h],
        layers: vec![],
        baked: vec![],
        substitutions: vec![],
        flattened: false,
        embedded_profile: false,
        approximate_color: f.depth == 32 || matches!(f.mode, 4 | 9),
    };
    r.block(false)?;
    let mut resources = r.block(false)?;
    while !resources.0.is_empty() {
        f.check()?;
        resources.take(4)?;
        d.embedded_profile |= resources.word()? == 1039;
        let n = resources.byte()? as usize;
        resources.take(n + 1 - n % 2)?;
        let len = resources.num()?;
        resources.take(len)?;
        resources.take(len % 2)?;
    }
    let mut outer = r.block(big)?;
    let mut info = Bytes(&[]);
    if !outer.0.is_empty() {
        info = outer.block(big)?;
        if outer.0.len() >= 4 {
            outer.block(false)?;
        }
        while outer.0.len() >= 12 {
            f.check()?;
            let sig = outer.key()?;
            let tag = outer.key()?;
            let v = outer.block(sig == *b"8B64" || big && wide(tag))?;
            if matches!(
                (f.depth, &tag),
                (16, b"Lr16") | (32, b"Lr32") | (8, b"Layr")
            ) {
                info = v
            }
            outer.take((4 - v.0.len() % 4) % 4)?;
        }
    }
    let signed = if info.0.is_empty() {
        0
    } else {
        info.word()? as i16
    };
    let n = signed.unsigned_abs() as usize;
    if n > 2048 {
        return Err(LIMIT);
    }
    let mut records = Vec::new();
    for _ in 0..n {
        f.check()?;
        records.push(record(&mut info, &f)?)
    }
    let mut budget = MAX;
    let mut pixels = 32_000_000usize;
    let mut missing = false;
    let mut stack = Vec::new();
    for a in records {
        f.check()?;
        let mut planes = vec![Vec::new(); f.colors() + 2];
        for (id, len) in a.channels {
            let mut src = Bytes(info.take(len)?);
            let (index, rect) = match id {
                -2 => (f.colors() + 1, a.mask.ok_or(BAD)?.0),
                -1 => (f.colors(), a.rect),
                i if i >= 0 && (i as usize) < f.colors() => (i as usize, a.rect),
                _ => continue,
            };
            if len == 0 {
                continue;
            }
            planes[index] = src.planes(rect, 1, &f, &mut budget)?.remove(0);
            if !src.0.is_empty() {
                return Err(BAD);
            }
        }
        if a.section == 3 {
            if stack.len() >= 64 {
                return Err(LIMIT);
            }
            stack.push(d.layers.len());
            continue;
        }
        let mut p = a.part;
        for kind in &a.kinds {
            p.marks.push((*kind).into());
            d.baked.push((p.name.clone(), *kind))
        }
        let (mode, approx) = blend(a.key);
        if approx {
            p.marks.push(replacement(a.key, mode));
            d.substitutions.push((p.name.clone(), a.key, mode))
        }
        p.blend = mode;
        if p.folder {
            let start = stack.pop().ok_or(BAD)?;
            let parent = d.layers.len();
            for child in &mut d.layers[start..] {
                if child.parent.is_none() {
                    child.parent = Some(parent)
                }
            }
            if a.mask.is_some() {
                missing = true
            }
        } else if a.rect.w * a.rect.h == 0 || planes[..f.colors()].iter().any(Vec::is_empty) {
            if a.kinds.is_empty() && a.rect.w * a.rect.h == 0 {
                p.size = [1, 1];
                p.rgba = vec![0; 4]
            } else {
                missing = true
            }
        } else {
            pixels = pixels.checked_sub(a.rect.w * a.rect.h).ok_or(LIMIT)?;
            let alpha = &planes[f.colors()];
            let mask = &planes[f.colors() + 1];
            if a.mask.is_some_and(|(_, _, flags)| flags & 2 == 0) && mask.is_empty() {
                missing = true
            }
            p.rgba.reserve(a.rect.w * a.rect.h * 4);
            for y in 0..a.rect.h {
                f.check()?;
                for x in 0..a.rect.w {
                    let i = y * a.rect.w + x;
                    p.rgba.extend(pixel(&f, &planes, i));
                    let mut m = 255;
                    if let Some((bounds, bg, flags)) = a.mask
                        && flags & 2 == 0
                        && !mask.is_empty()
                    {
                        let (dx, dy) = if flags & 1 == 0 {
                            (a.rect.x, a.rect.y)
                        } else {
                            (0, 0)
                        };
                        let u = x as i64 + dx as i64 - bounds.x as i64;
                        let v = y as i64 + dy as i64 - bounds.y as i64;
                        m = if (0..bounds.w as i64).contains(&u)
                            && (0..bounds.h as i64).contains(&v)
                        {
                            mask[v as usize * bounds.w + u as usize]
                        } else {
                            bg
                        };
                        if flags & 4 != 0 {
                            m = 255 - m
                        }
                    }
                    p.rgba.push(
                        ((alpha.get(i).copied().unwrap_or(255) as u32 * p.fill as u32 * m as u32
                            + 32512)
                            / 65025) as u8,
                    );
                }
            }
        }
        d.layers.push(p);
    }
    if !stack.is_empty() {
        return Err(BAD);
    }
    let flat = missing || d.layers.is_empty();
    if flat && r.0.is_empty() {
        return Err(
            "レイヤーの画像も全体の画像もありません。互換性を優先して保存し直してください。",
        );
    }
    if !r.0.is_empty() {
        let planes = r.planes(canvas, count, &f, &mut budget)?;
        if flat {
            d.layers.clear();
            d.flattened = true;
            let mut p = Part {
                name: "全体".into(),
                size: [w, h],
                visible: true,
                opacity: 255,
                fill: 255,
                ..Default::default()
            };
            for i in 0..w * h {
                if i % w == 0 {
                    f.check()?
                }
                let mut rgb = pixel(&f, &planes, i);
                let alpha = if signed < 0 && count > f.colors() {
                    planes[f.colors()][i]
                } else {
                    255
                };
                if alpha > 0 && alpha < 255 {
                    for v in &mut rgb {
                        *v = 255 - ((255 - *v as u32) * 255 / alpha as u32).min(255) as u8
                    }
                }
                p.rgba.extend(rgb);
                p.rgba.push(alpha);
            }
            d.layers.push(p)
        }
    }
    Ok(d)
}
