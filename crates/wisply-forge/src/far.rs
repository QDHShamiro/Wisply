//! Buildings seen from far away: single tiles, louvres, curtain folds and small fittings are left out.
//! Used for the coarser levels of `--lod`, and for a whole scene once its buildings get too heavy.

use crate::mesh::Raw;
use crate::scene::{Prim, Scene};
use std::collections::HashMap;
use std::sync::Arc;

/// Two detailed houses stay below this, a street does not.
const ENOUGH: usize = 100_000;

/// `scene` with the light meshes of its buildings, or `None` when it stays as it is. `lod` is the
/// detail (1 = normal, 0.5 = the next coarser level, 2 = a photo or a film, which keep everything).
pub fn lighter(scene: &Scene, lod: f32) -> Option<Scene> {
    if lod > 1.0 {
        return None;
    }
    let bodies = || scene.parts.iter().flat_map(|p| &p.bodies);
    let heavy: usize = bodies()
        .map(|b| match &b.prim {
            Prim::Mesh(m) if m.1.is_some() => m.0.tri.len() * b.copies.len(),
            _ => 0,
        })
        .sum();
    if heavy == 0 || (lod == 1.0 && heavy <= ENOUGH) {
        return None;
    }
    let mut out = scene.clone();
    // the same house twice keeps sharing one mesh
    let mut made: HashMap<*const Raw, Arc<Raw>> = HashMap::new();
    for p in out.parts.iter_mut() {
        let mut changed = false;
        for b in p.bodies.iter_mut() {
            let Prim::Mesh(m) = &mut b.prim else { continue };
            let Some(far) = m.1.clone() else { continue };
            let new = made
                .entry(Arc::as_ptr(&far))
                .or_insert_with(|| if lod < 1.0 { Arc::new(far.without_small(0.1 / lod)) } else { far.clone() });
            changed |= !Arc::ptr_eq(new, &m.0);
            m.0 = new.clone();
        }
        if changed {
            p.of = None;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use crate::extras::build_seeded;
    use crate::pipeline::{BuildOpts, mesh_scene_lod};

    fn tris(src: &str, lod: f32) -> (usize, bool) {
        let s = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false).scene;
        let m = mesh_scene_lod(&s, &mut Vec::new(), lod);
        (m.tri_count(), m.nodes.iter().all(|n| n.closed))
    }

    #[test]
    fn a_street_is_light_and_one_house_keeps_its_tiles() {
        let house = |n: usize| -> String {
            (0..n).map(|i| format!("building 9 8 2 style=house roof=gable seed={i} at {} 0 0\n", i * 14)).collect()
        };
        let (one, film) = (tris(&house(1), 1.0), tris(&house(5), 2.0));
        let (street, far, farther) = (tris(&house(5), 1.0), tris(&house(5), 0.5), tris(&house(5), 0.25));
        assert!(one.0 > 25_000, "{one:?}");
        assert!(film.0 > 4 * one.0, "a film keeps the tiles: {film:?}");
        assert!(3 * street.0 < film.0, "{street:?} {film:?}");
        assert!(far.0 < street.0 * 8 / 10 && farther.0 < far.0 * 8 / 10, "{street:?} {far:?} {farther:?}");
        assert!(one.1 && street.1 && far.1 && farther.1, "every level stays watertight");
    }

    #[test]
    fn the_levels_of_a_house_get_coarser() {
        let opts = BuildOpts { lod: 3, ..Default::default() };
        let b = build_seeded("t.forge", "building 9 8 2 style=house seed=1\n", &opts, 0).0.unwrap();
        let sum = |k: &str| -> usize {
            let of = b.model.nodes.iter().filter(|n| n.name.ends_with(k));
            of.flat_map(|n| &n.prims).map(|p| p.mesh.tri_count()).sum()
        };
        let (a, c, d) = (sum("_LOD0"), sum("_LOD1"), sum("_LOD2"));
        assert!(c * 2 < a && d * 10 < c * 8 && d > 500, "{a} {c} {d}");
    }
}
