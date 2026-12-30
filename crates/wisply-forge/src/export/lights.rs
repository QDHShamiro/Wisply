//! The lamps of furnished buildings as `KHR_lights_punctual`, so an engine lights the rooms too.
//! A model without such a building gets nothing, its file stays as it was.

use crate::cine::indoor::WARM;
use crate::pipeline::Model;

/// Lights in one file; engines draw only a handful per object anyway.
const MAX_LIGHTS: usize = 256;
/// Candela per unit of lamp power: a ceiling lamp comes out as strong as a normal bulb.
const CANDELA: f32 = 30.0;

/// The root entry listing the lights and one node per lamp, `None` without lamps.
pub fn punctual(model: &Model) -> Option<(String, Vec<String>)> {
    let houses = &model.nature.as_ref()?.houses;
    let mut powers: Vec<f32> = Vec::new();
    let mut nodes = Vec::new();
    let lamps =
        houses.iter().flat_map(|h| h.plan.storeys.iter().flat_map(move |s| s.lamps.iter().map(move |l| (h, l))));
    for (house, lamp) in lamps.take(MAX_LIGHTS) {
        let p = house.place.apply(lamp.at) + model.shift;
        if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
            continue;
        }
        let kind = powers.iter().position(|&x| x == lamp.power).unwrap_or_else(|| {
            powers.push(lamp.power);
            powers.len() - 1
        });
        nodes.push(format!(
            "{{\"name\":\"light_{}\",\"translation\":[{},{},{}],\"extensions\":{{\"KHR_lights_punctual\":{{\"light\":{kind}}}}}}}",
            nodes.len(),
            p.x,
            p.y,
            p.z
        ));
    }
    let lights: Vec<String> = powers
        .iter()
        .map(|p| {
            format!(
                "{{\"type\":\"point\",\"color\":[{},{},{}],\"intensity\":{},\"range\":8}}",
                WARM.x,
                WARM.y,
                WARM.z,
                p * CANDELA
            )
        })
        .collect();
    (!nodes.is_empty()).then(|| (format!("\"KHR_lights_punctual\":{{\"lights\":[{}]}}", lights.join(",")), nodes))
}
