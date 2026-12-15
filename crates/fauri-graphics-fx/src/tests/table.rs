//! The table format: defaults, names that lead nowhere.

use super::table;
use crate::def::{Body, Element, GlowScaled, Paint, Range, Scaled, Table, default_rainbow};

#[test]
fn a_table_parses_with_its_defaults() {
    let table = table();
    assert_eq!(table.problems(), Vec::<String>::new());
    assert_eq!((table.textures.len(), table.meshes.len(), table.effects.len()), (2, 1, 6));
    // No rainbow of its own: the default one.
    assert_eq!(table.rainbow, default_rainbow());
    let pop = &table.effects["pop"];
    assert_eq!(pop.front, 0.3);
    let Element::Burst(burst) = &pop.elements[0] else { panic!("a burst first") };
    assert_eq!((burst.count, burst.speed, burst.speed_mul, burst.alpha), (5, Range(1.0, 2.0), Range::ONE, 1.0));
    assert_eq!((burst.over_life, burst.color.clone(), burst.scaled.clone()), ((1.0, 0.0), Paint::default(), Vec::<Scaled>::new()));
    let Element::Glow(glow) = &pop.elements[1] else { panic!("a glow second") };
    assert_eq!((glow.scaled, glow.alpha), (GlowScaled::To, [(0.0, 1.0), (0.5, 1.0), (1.0, 0.0)]));
    let Element::Flight(flight) = &table.effects["fly"].elements[0] else { panic!("a flight") };
    assert_eq!((&flight.body, flight.scale, flight.ribbons[0].life), (&Body::Item, 1.0, 0.25));
}

#[test]
fn a_dangling_name_is_found() {
    let table: Table = ron::from_str(
        r#"#![enable(unwrap_variant_newtypes)]
        (effects: {"a": (elements: [Burst(texture: "none"), Burst(mesh: "none"), Flight(trail: "b"), Sub(effect: "a")])})"#,
    )
    .unwrap();
    assert_eq!(table.problems().len(), 3);
}

#[test]
fn an_unknown_field_is_refused() {
    let result: Result<Table, _> = ron::from_str(r#"(effects: {"a": (elements: [], colour: 1)})"#);
    assert!(result.is_err());
}
