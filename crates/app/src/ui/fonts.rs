#[cfg(test)]
use super::*;
pub(super) use render::fonts::system;
#[cfg(test)]
use {read_fonts::TableProvider, render::fonts::load};
// 色の小窓にある写しの印は日本語の書体に無いので、重なった二枚の紙を描く。
pub(super) fn copy_mark() -> eframe::egui::GlyphRasterizer {
    use eframe::egui::{Color32, ColorImage, GlyphBitmap, GlyphRasterizer, RasterizedGlyph, vec2};
    GlyphRasterizer::new("theorenderer::copy_mark", |ask| {
        if ask.cluster != "📋" {
            return None;
        }
        let n = ask.font_size_px.round().clamp(8., 256.) as usize;
        let line = (n / 14).max(1);
        let side = n * 2 / 3;
        let shift = n - side;
        let mut image = ColorImage::filled([n, n], Color32::TRANSPARENT);
        let mut sheet = |at: [usize; 2], hidden: bool| {
            for y in 0..side {
                for x in 0..side {
                    let edge = x.min(y).min(side - 1 - x).min(side - 1 - y) < line;
                    let (px, py) = (at[0] + x, at[1] + y);
                    if edge && !(hidden && px >= shift && py >= shift) {
                        image[(px, py)] = Color32::WHITE;
                    }
                }
            }
        };
        sheet([0, 0], true);
        sheet([shift, shift], false);
        Some(RasterizedGlyph {
            bitmap: GlyphBitmap {
                image,
                offset_px: vec2(0., -(n as f32) * 0.85),
                is_color: false,
            },
            advance_px: n as f32,
        })
    })
}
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
