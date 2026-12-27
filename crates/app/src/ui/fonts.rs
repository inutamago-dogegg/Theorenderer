#[cfg(test)]
use super::*;
pub(super) use render::fonts::system;
#[cfg(test)]
use {read_fonts::TableProvider, render::fonts::load};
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
