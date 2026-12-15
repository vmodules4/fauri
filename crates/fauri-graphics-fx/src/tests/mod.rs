//! Tests of the table format and of the runtime, on a small table of their own.

mod smoke;
mod table;

use crate::def::Table;

/// One effect of each kind, and effects starting effects.
const TABLE: &str = r#"#![enable(unwrap_variant_newtypes)]
(
    textures: {"dot": "dot.png", "line": "line.png"},
    meshes: {"chip": "chip.glb"},
    effects: {
        "pop": (front: 0.3, elements: [
            Burst(count: 5, texture: "dot", speed: (1.0, 2.0), life: 0.5, size: (0.1, 0.2)),
            Glow(texture: "dot", scale: (0.2, 2.0), scaled: To, life: 0.4),
        ]),
        "break": (elements: [
            Burst(count: 3, mesh: "chip", speed: 1.0, life: 0.3, size: 0.1),
            Burst(count: 2, texture: "dot", color: Tint(0.0), life: 0.3),
        ]),
        "fly": (elements: [
            Flight(body: Item, face: true, trail: "spark", arrival: "pop", ribbons: [(texture: "line", width: 0.1)]),
        ]),
        "spark": (elements: [Burst(texture: "dot", life: 0.1, back: 0.1, back_speed: 1.0)]),
        "twice": (elements: [Sub(effect: "pop", scale: 2.0)]),
        "streaks": (elements: [
            Burst(count: 4, texture: "line", size_xy: (1.6, 0.35), stretched: true, speed: 1.0, scaled: [Size]),
        ]),
    },
)"#;

fn table() -> Table {
    ron::from_str(TABLE).expect("the test table parses")
}
