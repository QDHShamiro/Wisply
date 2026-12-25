//! Strength and density of the materials `prove` knows. Typical values from data sheets and
//! handbooks, on the safe side; every result built on them is an estimate.

use crate::material::{Kind, Material};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Plastic,
    Resin,
    Metal,
    Wood,
    Mineral,
    /// cloth, leather, rubber: gives way, not meant to carry
    Soft,
}

#[derive(Clone, Copy, Debug)]
pub struct Mech {
    pub name: &'static str,
    /// Young's modulus, Pa
    pub e: f64,
    pub nu: f64,
    /// stress the part should stay below (yield, or bending strength), Pa
    pub strength: f64,
    /// kg per cubic metre
    pub rho: f64,
    pub class: Class,
}

const fn m(name: &'static str, gpa: f64, nu: f64, mpa: f64, rho: f64, class: Class) -> Mech {
    Mech { name, e: gpa * 1e9, nu, strength: mpa * 1e6, rho, class }
}

use Class::*;

// wood: along the grain; across it is about 20 times weaker
pub const TABLE: &[Mech] = &[
    m("pla", 3.5, 0.36, 50.0, 1240.0, Plastic),
    m("petg", 2.1, 0.38, 45.0, 1270.0, Plastic),
    m("abs", 2.1, 0.35, 38.0, 1040.0, Plastic),
    m("resin", 2.2, 0.38, 45.0, 1150.0, Resin),
    m("steel", 200.0, 0.30, 235.0, 7850.0, Metal),
    m("stainless", 193.0, 0.30, 215.0, 8000.0, Metal),
    m("aluminium", 69.0, 0.33, 150.0, 2700.0, Metal),
    m("iron", 100.0, 0.26, 150.0, 7200.0, Metal),
    m("copper", 117.0, 0.34, 70.0, 8960.0, Metal),
    m("brass", 100.0, 0.34, 120.0, 8500.0, Metal),
    m("bronze", 110.0, 0.34, 130.0, 8800.0, Metal),
    m("gold", 79.0, 0.42, 30.0, 19300.0, Metal),
    m("silver", 76.0, 0.37, 50.0, 10500.0, Metal),
    m("pine", 8.0, 0.35, 25.0, 500.0, Wood),
    m("oak", 9.5, 0.35, 40.0, 700.0, Wood),
    m("walnut", 9.0, 0.35, 40.0, 650.0, Wood),
    m("birch", 10.0, 0.35, 45.0, 650.0, Wood),
    m("cherry", 9.0, 0.35, 40.0, 600.0, Wood),
    m("mahogany", 8.5, 0.35, 35.0, 600.0, Wood),
    m("plywood", 6.0, 0.30, 25.0, 600.0, Wood),
    m("concrete", 30.0, 0.20, 2.5, 2400.0, Mineral),
    m("brick", 14.0, 0.20, 2.0, 1900.0, Mineral),
    m("marble", 50.0, 0.25, 7.0, 2700.0, Mineral),
    m("stone", 50.0, 0.25, 8.0, 2650.0, Mineral),
    m("sandstone", 15.0, 0.25, 4.0, 2300.0, Mineral),
    m("glass", 70.0, 0.22, 30.0, 2500.0, Mineral),
    m("ceramic", 60.0, 0.22, 30.0, 2300.0, Mineral),
    m("cardboard", 1.0, 0.30, 10.0, 700.0, Soft),
    m("rubber", 0.01, 0.45, 10.0, 1100.0, Soft),
    m("silicone", 0.005, 0.45, 5.0, 1100.0, Soft),
    m("fabric", 0.01, 0.30, 5.0, 400.0, Soft),
    m("leather", 0.05, 0.40, 15.0, 900.0, Soft),
];

fn table(name: &str) -> Mech {
    TABLE.iter().copied().find(|m| m.name == name).unwrap_or(TABLE[0])
}

/// A material named on the command line (`mat=pla`), with a few usual spellings.
pub fn by_name(word: &str) -> Option<Mech> {
    let w = word.to_ascii_lowercase();
    let w = match w.as_str() {
        "aluminum" | "alu" => "aluminium",
        "wood" => "pine",
        "ply" => "plywood",
        "metal" => "steel",
        other => other,
    };
    TABLE.iter().copied().find(|m| m.name == w).or_else(|| {
        let (preset, ..) = crate::material::lookup(w)?;
        let p = crate::material::preset(preset)?;
        Some(of_preset(p.name, p.kind))
    })
}

fn of_preset(name: &str, kind: Kind) -> Mech {
    let by = match name {
        "oak_old" => "oak",
        "driftwood" => "pine",
        "steel_brushed" | "steel_rusty" | "rust" | "chrome" | "gunmetal" => "steel",
        "aluminum" => "aluminium",
        "granite" | "asphalt" | "gravel" => "stone",
        "plaster" | "soil" | "sand" | "snow" => "sandstone",
        "terracotta" | "porcelain" => "ceramic",
        "paper" => "cardboard",
        "canvas" => "fabric",
        n if TABLE.iter().any(|m| m.name == n) => return table(n),
        n if n.starts_with("plastic") => "pla",
        n if n.starts_with("glass") => "glass",
        n if n.starts_with("fabric") => "fabric",
        _ => match kind {
            Kind::Wood | Kind::Bark => "pine",
            Kind::Metal | Kind::Brushed | Kind::Rusty => "steel",
            Kind::Rubber => "rubber",
            Kind::Wool | Kind::Linen | Kind::Pinstripe | Kind::Plaid => "fabric",
            Kind::Leather => "leather",
            // plain colours and paint: printed plastic is the usual meaning
            _ => "pla",
        },
    };
    table(by)
}

pub fn of(material: &Material) -> Mech {
    match material.preset {
        Some(p) => of_preset(p.name, p.kind),
        None => table("pla"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_presets_find_their_data() {
        assert_eq!(by_name("PLA").unwrap().rho, 1240.0);
        assert_eq!(by_name("aluminum").unwrap().name, "aluminium");
        assert_eq!(by_name("steel_brushed").unwrap().name, "steel");
        assert!(by_name("unobtainium").is_none());
        for p in crate::material::PRESETS {
            let m = of_preset(p.name, p.kind);
            assert!(m.e > 0.0 && m.strength > 0.0 && m.rho > 0.0, "{}", p.name);
        }
    }
}
