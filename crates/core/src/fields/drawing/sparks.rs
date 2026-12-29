use super::*;

pub(super) fn register(m: &mut Fields) {
    add(
        m,
        [
            field(Layer, "spark_origin", "出る所", Type::Points),
            link(Layer, "spark_surface", "粒が出る面", Object),
            link(Layer, "spark_stamp", "粒に使う絵や形", Layer),
            flag(Layer, "spark_line", "筋にする", true),
            flag(Layer, "spark_shrink", "縮む", false),
            color(Layer, "spark_color", "粒の色"),
        ],
    );
    for (name, label, unit, initial, min, max) in [
        (
            "spark_start",
            "出始め",
            "秒",
            0.,
            -10000000000.,
            10000000000.,
        ),
        ("spark_angle", "向き", "度", -90., -360., 360.),
        ("spark_spread", "広がり", "度", 70., 0., 360.),
        ("spark_speed", "速さ", "px/秒", 160., 0., 4096.),
        ("spark_rate", "毎秒の数", "粒/秒", 80., 0., 50000.),
        ("spark_burst", "一度に出る数", "粒", 24., 0., 50000.),
        ("spark_life", "寿命", "秒", 1., 0.01, 30.),
        ("spark_gravity", "落下の加速度", "px/秒²", 180., 0., 8192.),
        ("spark_drag", "空気の抵抗", "毎秒", 0.5, 0., 20.),
        ("spark_size", "大きさ", "px", 3., 0.25, 128.),
        ("spark_variation", "ばらつき", "%", 35., 0., 90.),
    ] {
        add(m, [num(Layer, name, label, unit, initial).range(min, max)]);
    }
}
