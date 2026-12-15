//! Looks for names in the table that lead nowhere.

use super::{Body, Element, Table};

impl Table {
    /// Every texture, mesh or effect an element refers to and the table does not have.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (name, effect) in &self.effects {
            let (mut textures, mut meshes, mut effects) = (Vec::new(), Vec::new(), Vec::new());
            for element in &effect.elements {
                match element {
                    Element::Burst(burst) if burst.mesh.is_empty() => textures.push(&burst.texture),
                    Element::Burst(burst) => meshes.push(&burst.mesh),
                    Element::Glow(glow) => textures.push(&glow.texture),
                    Element::Flight(flight) => {
                        if let Body::Sprite(sprite) = &flight.body {
                            textures.push(&sprite.texture);
                        }
                        textures.extend(flight.ribbons.iter().map(|ribbon| &ribbon.texture));
                        effects.extend([&flight.trail, &flight.arrival].into_iter().filter(|effect| !effect.is_empty()));
                    }
                    Element::Sub(sub) => effects.push(&sub.effect),
                }
            }
            let missing = |kind: &str, names: Vec<&String>, known: &dyn Fn(&str) -> bool| {
                names.into_iter().filter(|other| !known(other)).map(|other| format!("effect {name:?}: unknown {kind} {other:?}")).collect::<Vec<_>>()
            };
            problems.extend(missing("texture", textures, &|texture| self.textures.contains_key(texture)));
            problems.extend(missing("mesh", meshes, &|mesh| self.meshes.contains_key(mesh)));
            problems.extend(missing("effect", effects, &|effect| self.effects.contains_key(effect)));
        }
        problems.sort();
        problems
    }
}
