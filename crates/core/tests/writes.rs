// 一筆ごとの控えで、触っていない絵や画像まで書き直さないこと。書き込み量は使う人のSSDの寿命に当たる。
#![cfg(target_os = "linux")]
use std::{fs, path::Path};
use theo_core::{
    Edit, Editor, Id, Item, Kind, Project, Value,
    storage::{self, Mode, Writer},
};

fn written() -> u64 {
    fs::read_to_string("/proc/self/io")
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("wchar: ")?.parse().ok())
        .unwrap()
}
fn put(w: &Writer, e: &Editor, mode: Mode) -> f64 {
    let before = written();
    w.submit(e.project(), mode).recv().unwrap().unwrap();
    while w.past().keeping() {
        std::thread::yield_now();
    }
    (written() - before) as f64 / 1e6
}
fn stroke(e: &mut Editor, size: f32, y: f32, len: f32) {
    e.workspace().brush.diameter = size;
    e.workspace().brush.color = [(y as u32 % 251) as u8, 90, (size as u32 % 241) as u8];
    e.begin([200., y]).unwrap();
    for i in 1..=8 {
        e.line([200. + len * i as f32 / 8., y]).unwrap();
    }
    e.finish(false);
}

#[test]
fn one_stroke_does_not_rewrite_the_whole_work() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("writes-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let root = dir.join("work");
    let mut e = Editor::new(Project::new("書き込み".into(), 1920, 1080).unwrap());
    for n in 0..3 {
        if n > 0 {
            e.edit(Edit::Add(format!("絵{n}"))).unwrap();
        }
        for y in 0..6 {
            stroke(&mut e, 400., y as f32 * 200., 1600.);
        }
    }
    let w = Writer::new(root.clone());
    println!("新しい作品 {:.1} MB", put(&w, &e, Mode::Create));
    let picture = dir.join("photo.png");
    let mut noise = vec![0u8; 5_000_000];
    let mut x = 1u32;
    for b in &mut noise {
        x = x.wrapping_mul(1664525).wrapping_add(1013904223);
        *b = (x >> 24) as u8;
    }
    fs::write(&picture, noise).unwrap();
    let id: Id = e.project().next_id(Kind::Asset);
    let op = storage::import_asset(
        &root,
        &picture,
        Item::new(id, None).with("type", Value::Choice("image".into())),
    )
    .unwrap()
    .finish()
    .unwrap();
    e.manual(vec![op]).unwrap();
    put(&w, &e, Mode::Recovery);
    let mut small: f64 = 0.;
    for n in 0..4 {
        stroke(&mut e, 12., 100. + n as f32 * 40., 300.);
        small = small.max(put(&w, &e, Mode::Recovery));
    }
    println!("12pxの短い線 最大 {small:.2} MB");
    stroke(&mut e, 500., 500., 1500.);
    println!("500pxの長い線 {:.2} MB", put(&w, &e, Mode::Recovery));
    let save = put(&w, &e, Mode::Save);
    let same = put(&w, &e, Mode::Save);
    println!("保存 {save:.2} MB、変えずに保存 {same:.2} MB");
    assert!(small < 0.5 && save < 0.5 && same < 0.5);
    drop(w);
    fs::remove_dir_all(dir).unwrap();
}
