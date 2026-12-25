//! Decimated cloth keeps the texture coordinates of the fine body, and a few of its triangles end
//! up folded over or squeezed to a line in the texture: a stitched line there is drawn across a
//! whole face as a hatched patch. Those faces get a place of their own above the unwrap.

use crate::math::V3;
use crate::mesh::Mesh;

/// Metres one texel spans on a moved face, and the margin round it in texels.
const FINE: f32 = 0.0016;
const PAD: usize = 3;
/// Metres one texel may span before a face counts as squeezed.
const COARSE: f32 = 0.0035;

/// A face laid flat, in texels, with the box it needs.
struct Flat {
    face: usize,
    at: [[f32; 2]; 3],
    w: usize,
    h: usize,
}

/// Move the folded and squeezed faces of `m` into free texture above the rest. `n` is the side of
/// the texture that will be baked. Faces beyond the room there keep their place.
pub(super) fn unsqueeze(m: &mut Mesh, n: usize) {
    if m.uv.len() != m.pos.len() || m.nrm.len() != m.pos.len() {
        return;
    }
    let size = n as f32;
    let top = m.uv.iter().fold(0.0f32, |a, t| a.max(t[1]));
    let from = ((top * size).ceil() as usize + 4).min(n);
    let turn = |m: &Mesh, t: &[u32]| {
        let [a, b, c] = [0, 1, 2].map(|k| m.uv[t[k] as usize]);
        ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) * size * size
    };
    // the way round most faces go in the texture
    let way = if m.idx.chunks_exact(3).filter(|t| turn(m, t) > 0.0).count() * 6 > m.idx.len() { 1.0 } else { -1.0 };
    let mut bad: Vec<Flat> = Vec::new();
    for (face, t) in m.idx.chunks_exact(3).enumerate() {
        let p = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        if (p[1] - p[0]).cross(p[2] - p[0]).len() < 4e-5 {
            continue;
        }
        if turn(m, t) * way > 0.0 && widest(p, [0, 1, 2].map(|k| m.uv[t[k] as usize]), size) <= COARSE {
            continue;
        }
        // the triangle laid flat: the first side along u
        let along = (p[1] - p[0]).norm();
        let third = p[2] - p[0];
        let flat =
            [(0.0, 0.0), ((p[1] - p[0]).len(), 0.0), (third.dot(along), (third - along * third.dot(along)).len())];
        let lo = flat.iter().fold(f32::MAX, |a, q| a.min(q.0));
        let wide = flat.iter().fold(f32::MIN, |a, q| a.max(q.0)) - lo;
        let tall = flat[2].1;
        // a huge face gets coarser rather than a quarter of the texture
        let k = (1.0 / FINE).min(size * 0.25 / wide.max(tall).max(1e-4));
        // turned the same way as the rest, so the normal map keeps its handedness
        let at = flat.map(|q| [(q.0 - lo) * k, (if way > 0.0 { q.1 } else { tall - q.1 }) * k]);
        let side = |v: f32| (v * k).ceil() as usize + 2 * PAD;
        bad.push(Flat { face, at, w: side(wide), h: side(tall) });
    }
    // shelves, tallest first
    bad.sort_by(|a, b| b.h.cmp(&a.h).then(a.face.cmp(&b.face)));
    let (mut x, mut y, mut shelf) = (0, from, 0);
    for f in &bad {
        if x + f.w > n {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        if y + f.h > n {
            continue;
        }
        for (c, at) in f.at.iter().enumerate() {
            let v = m.idx[3 * f.face + c] as usize;
            m.idx[3 * f.face + c] = m.pos.len() as u32;
            let (pos, nrm) = (m.pos[v], m.nrm[v]);
            m.pos.push(pos);
            m.nrm.push(nrm);
            m.uv.push([((x + PAD) as f32 + at[0]) / size, ((y + PAD) as f32 + at[1]) / size]);
        }
        x += f.w;
        shelf = shelf.max(f.h);
    }
}

/// Metres of the face that one texel covers along its worst direction.
fn widest(p: [V3; 3], uv: [[f32; 2]; 3], size: f32) -> f32 {
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let d = [1, 2].map(|k| [(uv[k][0] - uv[0][0]) * size, (uv[k][1] - uv[0][1]) * size]);
    let det = d[0][0] * d[1][1] - d[1][0] * d[0][1];
    if det.abs() < 1e-6 {
        return f32::MAX;
    }
    let u = (e1 * d[1][1] - e2 * d[0][1]) * (1.0 / det);
    let v = (e2 * d[0][0] - e1 * d[1][0]) * (1.0 / det);
    let (a, b, c) = (u.dot(u), u.dot(v), v.dot(v));
    ((a + c) * 0.5 + (((a - c) * 0.5).powi(2) + b * b).sqrt()).max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v3;

    #[test]
    fn a_squeezed_face_gets_room_and_the_rest_stays() {
        let mut m = Mesh::default();
        let p = [v3(0.0, 0.0, 0.0), v3(0.04, 0.0, 0.0), v3(0.0, 0.04, 0.0)];
        // one face mapped fairly, one squeezed almost to a line
        for uv in [[[0.1, 0.1], [0.2, 0.1], [0.1, 0.2]], [[0.3, 0.1], [0.4, 0.1], [0.35, 0.1002]]] {
            for (p, uv) in p.iter().zip(uv) {
                m.idx.push(m.pos.len() as u32);
                m.pos.push(*p);
                m.nrm.push(v3(0.0, 0.0, 1.0));
                m.uv.push(uv);
            }
        }
        let before = m.uv.clone();
        unsqueeze(&mut m, 512);
        assert_eq!(m.idx[..3], [0, 1, 2]);
        assert_eq!(&m.uv[..6], &before[..]);
        let ids = [3, 4, 5].map(|k| m.idx[k] as usize);
        assert!(widest(ids.map(|v| m.pos[v]), ids.map(|v| m.uv[v]), 512.0) < 0.002);
        assert!(ids.iter().all(|&v| m.uv[v][1] > 0.2 && m.uv[v][1] < 1.0));
    }
}
