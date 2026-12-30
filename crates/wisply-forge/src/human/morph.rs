//! What a person carries besides the rig: the pose it stands in and the face shapes that
//! exporters turn into morph targets.

use super::Skin;
use super::express::SHAPES;
use crate::math::FastMap;
use crate::math::V3;

#[derive(Clone, Debug, Default)]
pub struct SkinExtra {
    /// the still pose the meshes were built in, empty for the T-pose
    pub pose: String,
    /// head vertices and, for each, its offset in every shape of `SHAPES`
    pub at: Vec<V3>,
    pub delta: Vec<[V3; 8]>,
}

impl Skin {
    /// Names of the morph targets, empty when this figure has none.
    pub fn shape_names(&self) -> &'static [&'static str] {
        if self.extra.at.is_empty() { &[] } else { &SHAPES }
    }

    /// For every shape the offset of every point of a mesh of this figure. Points are matched by
    /// their exact position, which the mesh shares with the list made when it was built.
    pub fn shapes_for(&self, pts: &[V3]) -> Vec<Vec<V3>> {
        let key = |p: V3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
        let mut at = FastMap::default();
        for (i, &p) in self.extra.at.iter().enumerate() {
            at.entry(key(p)).or_insert(i);
        }
        let found: Vec<Option<usize>> = pts.iter().map(|&p| at.get(&key(p)).copied()).collect();
        (0..self.shape_names().len())
            .map(|s| found.iter().map(|f| f.map_or(V3::ZERO, |i| self.extra.delta[i][s])).collect())
            .collect()
    }
}
