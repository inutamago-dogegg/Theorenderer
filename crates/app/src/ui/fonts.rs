use super::*;
use read_fonts::{FileRef, TableProvider, types::NameId};
pub(super) fn missing() {
    const MESSAGE: &str =
        "Japanese font not found. Install Noto Sans CJK JP and restart Theorenderer.";
    #[cfg(windows)]
    unsafe {
        use windows::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
            core::HSTRING,
        };
        let _ = MessageBoxW(
            None,
            &HSTRING::from(MESSAGE),
            &HSTRING::from("Theorenderer"),
            MB_ICONERROR,
        );
    }
    #[cfg(unix)]
    rfd::MessageDialog::new()
        .set_title("Theorenderer")
        .set_description(MESSAGE)
        .set_level(rfd::MessageLevel::Error)
        .show();
}
fn readable(font: &FontData) -> bool {
    read_fonts::FontRef::from_index(font.bytes(), font.index)
        .ok()
        .and_then(|f| f.cmap().ok())
        .is_some_and(|map| {
            "空山湖光レイヤーひらがな作品Aa123"
                .chars()
                .all(|c| map.map_codepoint(c).is_some())
        })
}
#[cfg(windows)]
fn face(file: &str, family: &str, weight: u16) -> Option<FontData> {
    let dir = PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:/Windows".into()))
        .join("Fonts");
    let bytes = fs::read(dir.join(file)).ok()?;
    let index = FileRef::new(&bytes).ok()?.fonts().position(|f| {
        let Ok(f) = f else { return false };
        let Ok(names) = f.name() else { return false };
        (family == "Noto Sans JP" || f.os2().is_ok_and(|os| os.us_weight_class() == weight))
            && names.name_record().iter().any(|n| {
                n.name_id() == NameId::FAMILY_NAME
                    && n.string(names.string_data())
                        .is_ok_and(|s| s.to_string() == family)
            })
    })?;
    let mut data = FontData::from_owned(bytes);
    data.index = index as u32;
    if family == "Noto Sans JP" {
        data.tweak.coords.push(b"wght", weight as f32);
    }
    readable(&data).then_some(data)
}
fn load(_skip: usize) -> FontDefinitions {
    let mut fonts = FontDefinitions::empty();
    #[cfg(windows)]
    for (regular, bold, name) in [
        ("YuGothM.ttc", "YuGothB.ttc", "Yu Gothic UI"),
        ("meiryo.ttc", "meiryob.ttc", "Meiryo"),
        ("msgothic.ttc", "", "MS UI Gothic"),
        ("YuGothR.ttc", "YuGothB.ttc", "Yu Gothic"),
        ("BIZ-UDGothicR.ttc", "BIZ-UDGothicB.ttc", "BIZ UDGothic"),
        ("NotoSansJP-VF.ttf", "NotoSansJP-VF.ttf", "Noto Sans JP"),
        ("msmincho.ttc", "", "MS Mincho"),
        ("msyh.ttc", "msyhbd.ttc", "Microsoft YaHei"),
        ("malgun.ttf", "malgunbd.ttf", "Malgun Gothic"),
        ("segoeui.ttf", "segoeuib.ttf", "Segoe UI"),
        ("arial.ttf", "arialbd.ttf", "Arial"),
    ]
    .into_iter()
    .skip(_skip)
    {
        if let Some(normal) = face(regular, name, 400) {
            let key = name.to_owned();
            fonts.font_data.insert(key.clone(), Arc::new(normal));
            let mut strong = vec![key.clone()];
            if let Some(b) = face(bold, name, 700) {
                strong.insert(0, "Bold".into());
                fonts.font_data.insert("Bold".into(), Arc::new(b));
            }
            fonts
                .families
                .insert(FontFamily::Proportional, vec![key.clone()]);
            fonts.families.insert(FontFamily::Monospace, vec![key]);
            fonts
                .families
                .insert(FontFamily::Name("Bold".into()), strong);
            break;
        }
    }
    if fonts.font_data.is_empty() {
        for file in candidates() {
            let Ok(bytes) = fs::read(file) else { continue };
            let Ok(collection) = FileRef::new(&bytes) else {
                continue;
            };
            let mut normal = None;
            let mut bold = None;
            for (i, f) in collection.fonts().enumerate() {
                let Ok(f) = f else { continue };
                if !f.cmap().is_ok_and(|map| {
                    "空山湖光レイヤーひらがな作品Aa123"
                        .chars()
                        .all(|c| map.map_codepoint(c).is_some())
                }) {
                    continue;
                }
                let jp = f.name().is_ok_and(|names| {
                    names.name_record().iter().any(|n| {
                        n.name_id() == NameId::FAMILY_NAME
                            && n.string(names.string_data())
                                .is_ok_and(|v| v.to_string().contains("JP"))
                    })
                });
                let slot = if f.os2().is_ok_and(|os| os.us_weight_class() >= 600) {
                    &mut bold
                } else {
                    &mut normal
                };
                if jp || slot.is_none() {
                    *slot = Some(i as u32);
                }
            }
            let Some(index) = normal.or(bold) else {
                continue;
            };
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            if !readable(&data) {
                continue;
            }
            let key = "Japanese".to_owned();
            let mut strong = vec![key.clone()];
            if let Some(index) = bold {
                let mut b = data.clone();
                b.index = index;
                fonts.font_data.insert("Bold".into(), Arc::new(b));
                strong.insert(0, "Bold".into());
            }
            fonts.font_data.insert(key.clone(), Arc::new(data));
            fonts
                .families
                .insert(FontFamily::Proportional, vec![key.clone()]);
            fonts.families.insert(FontFamily::Monospace, vec![key]);
            fonts
                .families
                .insert(FontFamily::Name("Bold".into()), strong);
            break;
        }
    }
    fonts
}
fn candidates() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    for dir in [
        "/System/Library/Fonts",
        "/System/Library/Fonts/Supplemental",
        "/Library/Fonts",
    ] {
        if let Ok(entries) = fs::read_dir(dir) {
            let mut files = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p.file_name().unwrap().to_string_lossy();
                    n.contains("ヒラ")
                        || n.contains("Hiragino")
                        || n.contains("NotoSans")
                        || n.contains("Osaka")
                })
                .collect::<Vec<_>>();
            files.sort_by_key(|p| (!p.to_string_lossy().contains("W3"), p.clone()));
            paths.extend(files);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("fc-match")
            .args(["-s", "-f", "%{file}\n", "sans-serif:lang=ja"])
            .output()
        {
            paths.extend(
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .map(PathBuf::from),
            );
        }
        paths.push("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into());
    }
    if let Some(path) = env::var_os("THEORENDERER_JAPANESE_FONT") {
        paths.push(path.into())
    }
    paths
}
pub(super) fn system() -> FontDefinitions {
    static FONTS: std::sync::OnceLock<FontDefinitions> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| load(0)).clone()
}
#[test]
fn system_faces() {
    let fonts = system();
    let name = &fonts.families[&FontFamily::Proportional][0];
    let regular = fonts.font_data[name].index;
    let bold = fonts.font_data.get("Bold").map(|b| b.index);
    println!("{name} regular={regular} bold={bold:?}");
    if name == "Yu Gothic UI" {
        assert_eq!(regular, 1);
        assert_eq!(bold, Some(1));
    }
    if name == "Meiryo" {
        assert_eq!(regular, 0);
        assert_eq!(bold, Some(0));
    }
    assert_eq!(fonts.families[&FontFamily::Monospace][0], *name);
}

#[test]
fn fallback_faces() {
    for skip in [1, 2] {
        let fonts = load(skip);
        let name = &fonts.families[&FontFamily::Proportional][0];
        let data = &fonts.font_data[name];
        let face = read_fonts::FontRef::from_index(data.bytes(), data.index).unwrap();
        let cmap = face.cmap().unwrap();
        println!("skip={skip} {name} {}", data.index);
        {
            assert!(
                "空山湖光レイヤーAa123"
                    .chars()
                    .all(|c| cmap.map_codepoint(c).is_some())
            );
        }
        let ctx = Context::default();
        ctx.set_fonts(fonts);
        let mut out = ctx.run_ui(Default::default(), |ui| {
            ui.label("空山湖光レイヤーAa123");
        });
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!out.textures_delta.set.is_empty());
        // This font test inspects the atlas and text meshes without a GPU consumer.
        out.textures_delta.clear();
        assert!(!primitives.is_empty());
    }
}
