use super::*;

pub(in crate::ui::references) fn clock(t: f64) -> String {
    let n = (t * 10.).round() as u64;
    format!("{}:{:02}.{}", n / 600, n / 10 % 60, n % 10)
}
#[derive(Clone, Copy)]
pub(super) enum Icon {
    Play,
    Pause,
    Start,
    Loop,
    Close,
    Trash,
    More,
    Similar,
    Opposite,
    Link,
    Join,
    Restore,
    Draft,
    Retry,
}
pub(super) fn icon(ui: &mut Ui, k: Icon, name: &str, on: bool) -> Response {
    let (r, response) = ui.allocate_exact_size(vec2(30., 26.), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let v = ui.style().interact(&response);
    let p = ui.painter();
    p.rect_filled(
        r,
        5.,
        if on {
            Color32::from_rgb(30, 104, 115)
        } else {
            v.bg_fill
        },
    );
    let ink = if on {
        Color32::WHITE
    } else {
        v.fg_stroke.color
    };
    let point = |x: f32, y: f32| r.center() + vec2(x, y);
    let line = |a, b, c, d| {
        p.line_segment([point(a, b), point(c, d)], Stroke::new(1.8, ink));
    };
    let tri = |a, b, c| {
        p.add(Shape::convex_polygon(vec![a, b, c], ink, Stroke::NONE));
    };
    match k {
        Icon::Play => tri(point(-4., -7.), point(7., 0.), point(-4., 7.)),
        Icon::Pause => {
            for x in [-3., 3.] {
                p.rect_filled(Rect::from_center_size(point(x, 0.), vec2(3., 13.)), 0., ink);
            }
        }
        Icon::Start => {
            line(-6., -7., -6., 7.);
            tri(point(6., -7.), point(-4., 0.), point(6., 7.));
        }
        Icon::Loop | Icon::Retry => {
            for s in [-1., 1.] {
                line(-7. * s, -4. * s, 4. * s, -4. * s);
                line(-7. * s, -4. * s, -7. * s, 1. * s);
                tri(
                    point(3. * s, -8. * s),
                    point(8. * s, -4. * s),
                    point(3. * s, 0.),
                );
            }
        }
        Icon::Close => {
            line(-5., -5., 5., 5.);
            line(-5., 5., 5., -5.);
        }
        Icon::Similar | Icon::Opposite => {
            for y in [-3., 3.] {
                line(-6., y, 6., y);
            }
            if matches!(k, Icon::Opposite) {
                line(-4., 7., 4., -7.);
            }
        }
        Icon::Link | Icon::Join => {
            for x in [-4., 4.] {
                p.circle_stroke(point(x, 0.), 4.5, Stroke::new(1.6, ink));
            }
            if matches!(k, Icon::Join) {
                line(-4., 0., 4., 0.);
            }
        }
        Icon::More => {
            for x in [-6., 0., 6.] {
                p.circle_filled(point(x, 0.), 1.7, ink);
            }
        }
        Icon::Trash => {
            line(-7., -5., 7., -5.);
            line(-2., -7., 2., -7.);
            for x in [-5., 5.] {
                line(x, -3., x, 6.);
            }
            line(-5., 6., 5., 6.);
        }
        Icon::Restore => {
            line(-8., 5., 8., 5.);
            line(-8., 5., -8., -5.);
            line(-8., -5., -2., -5.);
            line(-2., -5., 0., -2.);
            line(0., -2., 8., -2.);
            line(8., -2., 8., 5.);
        }
        Icon::Draft => {
            line(-5., 4., 5., -6.);
            line(-3., 6., 7., -4.);
            line(-7., 7., -5., 4.);
            line(-7., 7., -3., 6.);
        }
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
}
pub(super) fn transport(ui: &mut Ui, playing: bool, paused: bool) -> Response {
    if playing {
        icon(ui, Icon::Pause, "曲を止める", true)
    } else {
        icon(
            ui,
            Icon::Play,
            if paused {
                "曲を続ける"
            } else {
                "曲を再生"
            },
            false,
        )
    }
}
