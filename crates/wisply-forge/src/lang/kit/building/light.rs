//! What lights the rooms of a building with `inside`: a lamp under every ceiling, the lamps of
//! the furniture and the windows, kept once per shape and placed like the parts of the building.

use super::facade::{Kind, plan};
use super::{PLINTH, Spec, WALL};
use crate::cine::indoor::{House, Lamp, MAX_HOUSES, Pane, Plan, Storey};
use crate::math::{Xf, v3};
use std::sync::Arc;

/// Power of the lamp under the ceiling.
const CEILING_LAMP: f32 = 2.0;

impl super::Interp<'_> {
    pub(super) fn light_rooms(&mut self, s: &Spec, lamps: Vec<(usize, Lamp)>) {
        let places = self.frames.iter().fold(vec![Xf::IDENTITY], |acc, f| super::super::cross(&acc, &f.copies));
        let free = MAX_HOUSES.saturating_sub(self.scene.nature.houses.len());
        if free == 0 {
            return;
        }
        let shape = Arc::new(rooms(s, lamps));
        let houses = places.into_iter().take(free).map(|at| House::new(shape.clone(), at));
        self.scene.nature.houses.extend(houses);
    }
}

fn rooms(s: &Spec, lamps: Vec<(usize, Lamp)>) -> Plan {
    let mut storeys: Vec<Storey> = (0..s.floors)
        .map(|f| Storey { lamps: vec![Lamp { at: s.ceiling_lamp(f), power: CEILING_LAMP }], panes: Vec::new() })
        .collect();
    for (floor, lamp) in lamps {
        storeys[floor].lamps.push(lamp);
    }
    for h in plan(s).iter().filter(|h| matches!(h.kind, Kind::Window | Kind::French | Kind::Shop)) {
        let face = s.face(h.side);
        let y = (h.y0 + h.y1) / 2.0;
        // a little inside the wall face, so the wall around the window does not sit in its light
        let at = face.p(h.u, y, 0.02 - WALL);
        let out = (face.p(h.u, y, 1.0) - face.p(h.u, y, 0.0)).norm();
        storeys[h.floor].panes.push(Pane {
            at,
            out: v3(out.x, 0.0, out.z),
            half: [h.w / 2.0 - 0.08, (h.y1 - h.y0) / 2.0 - 0.08],
        });
    }
    Plan { half: [s.w / 2.0 - WALL, s.d / 2.0 - WALL], base: PLINTH, height: s.h, margin: WALL * 0.5, storeys }
}
