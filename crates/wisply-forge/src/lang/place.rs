//! `use "chair" at 1 0 0`: a finished model put into this one as a group of parts, with its own
//! ground on y = 0 of the place. Its parts keep the way they were meshed on their own ([`Placed`]),
//! so ten chairs cost one chair, and one that was built before comes straight from the store.

use super::*;
use crate::creature::CreatureSpec;
use crate::human::HumanSpec;
use crate::library;
use crate::math::Aabb;
use crate::pipeline::{MeshOpts, scene_size};
use std::cell::Cell;
use std::io::ErrorKind;
use std::rc::Rc;

/// Parts, people and creatures of one scene after all copies.
pub(super) const MAX_PARTS: usize = 4000;
/// A model in a model in a model ...
const MAX_DEPTH: usize = 4;
/// Files read for used models in one build.
const MAX_READS: u32 = 1000;

/// The way from the built file to the one that is read now.
#[derive(Clone, Default)]
pub(super) struct Nest {
    chain: Vec<PathBuf>,
    reads: Rc<Cell<u32>>,
}

impl Nest {
    pub(super) fn top(file: &str) -> Nest {
        Nest { chain: std::fs::canonicalize(file).into_iter().collect(), ..Nest::default() }
    }
}

/// A used model, read once per source.
pub(super) struct Used {
    name: String,
    /// longest side of the model on its own
    unit: f32,
    /// its `origin` rule
    shift: V3,
    parts: Vec<Arc<Part>>,
    humans: Vec<HumanSpec>,
    creatures: Vec<CreatureSpec>,
    motion: crate::motion::Motion,
}

/// Text of a used model, the file its paths are relative to, and its own file (against loops).
struct Source {
    text: String,
    file: PathBuf,
    key: PathBuf,
}

/// Is this `use` a finished model (a bare name, or a file with a place) and not lines to include?
pub(super) fn is_model(l: &Line, rel: &str) -> bool {
    let placed = l.toks.get(2).is_some_and(|t| !t.s.starts_with('"'));
    placed || !(rel.starts_with("lib:") || Path::new(rel).extension().is_some())
}

fn dir_of(file: &Path) -> &Path {
    file.parent().unwrap_or(Path::new(""))
}

impl Interp<'_> {
    pub(super) fn place_stmt(&mut self, l: &Line, t: &Tok) -> Res<()> {
        let rel = t.s.trim_matches('"').to_string();
        let mut m = self.mods(l, 2, true)?;
        let outer = self.frames.iter().fold(vec![Xf::IDENTITY], |acc, f| cross(&acc, &f.copies));
        self.stand_group(l, &mut m, &outer);
        if m.round > 0.0
            || m.bevel > 0.0
            || m.seg.or(m.subd).is_some()
            || m.taper.or(m.blend).is_some()
            || m.detail.is_some()
        {
            self.warn(l, "a used model takes at, rot, scale, mirror, rep, ring, pivot, mat= and parent=; rest ignored");
        }
        let u = self.used_model(l, t, &rel)?;
        let spots = cross(&outer, &m.copies());
        let each = u.parts.len() + u.humans.len() + u.creatures.len();
        let have = self.scene.parts.len() + self.scene.humans.len() + self.scene.creatures.len();
        if have + each * spots.len() > MAX_PARTS {
            return Err(self.err(
                l,
                t,
                format!("{} x '{rel}' makes more than {MAX_PARTS} parts", spots.len()),
                "use fewer copies",
            ));
        }
        let painted: Vec<Arc<Part>>;
        let parts = if m.mat.is_none() && m.mat_params.is_empty() {
            &u.parts
        } else {
            painted = u.parts.iter().map(|p| self.paint(l, p, &m).map(Arc::new)).collect::<Res<_>>()?;
            &painted
        };
        let sc = &self.scene;
        let mut names: HashSet<String> = sc.parts.iter().map(|p| p.name.clone()).collect();
        names.extend(sc.humans.iter().map(|h| h.name.clone()).chain(sc.creatures.iter().map(|c| c.name.clone())));
        for x in &spots {
            let n = self.groups.entry(u.name.clone()).or_insert(0);
            *n += 1;
            let group = if *n == 1 { u.name.clone() } else { format!("{}_{n}", u.name) };
            // `chair_seat`; a model of one part is just `chair`
            let mut name = |own: &str| {
                let base = if each == 1 { group.clone() } else { format!("{group}_{own}") };
                let mut s = base.clone();
                let mut k = 2;
                while !names.insert(s.clone()) {
                    s = format!("{base}_{k}");
                    k += 1;
                }
                s
            };
            let at = x.then(&Xf::translate(u.shift));
            let size = at.det().abs().cbrt();
            let new: HashMap<&str, String> = parts.iter().map(|p| (p.name.as_str(), name(&p.name))).collect();
            if self.calls.len() < 2000 {
                self.calls.push((u.name.clone(), parts.iter().map(|p| new[p.name.as_str()].clone()).collect()));
            }
            for p in parts {
                let of = match &p.of {
                    Some(o) => Placed { at: at.then(&o.at), ..o.clone() },
                    None => Placed { part: p.clone(), unit: u.unit, at },
                };
                let bodies = p.bodies.iter().map(|b| Body { copies: cross(&[at], &b.copies), ..b.clone() });
                let own = p.parent.as_deref().and_then(|n| new.get(n)).cloned();
                let root = own.is_none();
                self.scene.parts.push(Part {
                    name: new[p.name.as_str()].clone(),
                    pivot: p.pivot.map(|v| at.apply(v)).or(m.pivot.filter(|_| root)),
                    parent: own.or_else(|| m.parent.clone()),
                    mat: p.mat.clone(),
                    blend: p.blend * size,
                    detail: p.detail,
                    bodies: bodies.collect(),
                    of: Some(of),
                    line: l.no,
                    file: l.file.clone(),
                });
            }
            self.scene.motion.place(&u.motion, &at, &new);
            // people and creatures stay upright: place, size and the way they look
            let still = (0..3).all(|i| (0..3).all(|j| if i == j { at.m[i][j] > 0.0 } else { at.m[i][j] == 0.0 }));
            let turned = |turn: f32| {
                let d = at.dir(Xf::rot_y(turn).dir(v3(0.0, 0.0, 1.0)));
                if still { turn } else { d.x.atan2(d.z).to_degrees() }
            };
            let sized = |v: f32| if (size - 1.0).abs() < 1e-5 { v } else { v * size };
            for h in &u.humans {
                self.scene.humans.push(HumanSpec {
                    name: name(&h.name),
                    line: l.no as usize,
                    at: at.apply(h.at),
                    turn: turned(h.turn),
                    height: sized(h.height),
                    ..h.clone()
                });
            }
            for c in &u.creatures {
                let length = if sized(1.0) == 1.0 { c.length } else { crate::creature::real_length(c) * size };
                self.scene.creatures.push(CreatureSpec {
                    name: name(&c.name),
                    line: l.no as usize,
                    at: at.apply(c.at),
                    turn: turned(c.turn),
                    length,
                    ..c.clone()
                });
            }
        }
        Ok(())
    }

    /// The part in the material of the `use` line.
    fn paint(&mut self, l: &Line, p: &Part, m: &Mods) -> Res<Part> {
        let mut q = p.clone();
        if let Some(mat) = &m.mat {
            q.mat = mat.clone();
            q.bodies.iter_mut().for_each(|b| b.mat = None);
        }
        self.apply_mat_params(l, &mut q.mat, &m.mat_params)?;
        for mat in q.bodies.iter_mut().filter_map(|b| b.mat.as_mut()) {
            self.apply_mat_params(l, mat, &m.mat_params)?;
        }
        if let Some(o) = &mut q.of {
            o.part = Arc::new(self.paint(l, &o.part.clone(), m)?);
        }
        Ok(q)
    }

    /// Next to this file, in the own library, or built before.
    fn model_source(&self, l: &Line, t: &Tok, rel: &str) -> Res<Source> {
        let (name, lib) = rel.strip_prefix("lib:").map_or((rel, false), |n| (n, true));
        let name = name.trim_end_matches(".forge");
        let file = format!("{name}.forge");
        let mut places = Vec::new();
        if !lib {
            places.push(dir_of(Path::new(&*l.file)).join(&file));
        }
        if !name.contains(['/', '\\']) {
            places.extend(library::lib_dir().map(|d| d.join(&file)));
        }
        let mut own = false;
        for p in places {
            let key = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if self.nest.chain.contains(&key) {
                own = true;
                continue;
            }
            match (self.loader)(&p) {
                Ok(text) => return Ok(Source { text, file: p, key }),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    let msg = format!("cannot read '{}': {e}", p.display());
                    return Err(self.err(l, t, msg, "check the path (relative to this file)"));
                }
            }
        }
        if !lib && let Some(k) = library::model(name) {
            if !self.nest.chain.contains(&k.path) {
                return Ok(Source { text: k.text, file: k.source, key: k.path });
            }
            own = true;
        }
        if own {
            return Err(self.err(l, t, format!("'{rel}' uses itself"), "build the used model under another name"));
        }
        let hint = match library::suggest(name) {
            Some(n) => format!("did you mean use \"{n}\"?"),
            None => format!("build {name}.forge once, or put it next to this file; `wisply-forge find` lists models"),
        };
        Err(self.err(l, t, format!("no model named '{rel}'"), hint))
    }

    fn used_model(&mut self, l: &Line, t: &Tok, rel: &str) -> Res<Arc<Used>> {
        let id = format!("{}|{rel}", dir_of(Path::new(&*l.file)).display());
        if let Some(u) = self.models.get(&id) {
            return Ok(u.clone());
        }
        if self.nest.chain.len() > MAX_DEPTH {
            return Err(self.err(l, t, "used models nest too deep", format!("at most {MAX_DEPTH} levels")));
        }
        let reads = self.nest.reads.get() + 1;
        if reads > MAX_READS {
            return Err(self.err(l, t, "too many used models", format!("at most {MAX_READS} files in one build")));
        }
        self.nest.reads.set(reads);
        let s = self.model_source(l, t, rel)?;
        let mut nest = self.nest.clone();
        nest.chain.push(s.key);
        let fname = s.file.to_string_lossy().replace('\\', "/");
        let p = parse_in(&fname, &s.text, self.loader, self.check_only, self.scene.seed, nest);
        let (errors, warns): (Vec<Diag>, Vec<Diag>) = p.diags.into_iter().partition(|d| d.is_error());
        let room = 50usize.saturating_sub(self.diags.iter().filter(|d| !d.is_error()).count());
        self.diags.extend(warns.into_iter().take(room));
        if !errors.is_empty() {
            self.diags.extend(errors);
            return Err(self.err(l, t, format!("'{rel}' has errors"), "fix that model first"));
        }
        let mut sc = p.scene;
        if !sc.photos.is_empty() {
            self.warn(l, format!("photo lines of '{rel}' are left out"));
        }
        let unit = scene_size(&sc);
        let b = bounds(&sc, unit, self.check_only);
        let shift = match sc.origin {
            Origin::Bottom => v3(0.0, -b.min.y, 0.0),
            Origin::Center => -b.center(),
            Origin::At(p) => -p,
            Origin::Keep => V3::ZERO,
        };
        // the face photo of a person from another folder is found from there
        let dir = dir_of(&s.file);
        if dir != dir_of(Path::new(&*self.scene.file)) {
            for (p, _) in sc.humans.iter_mut().filter_map(|h| h.face.as_mut()) {
                let full = dir.join(&*p);
                *p = std::path::absolute(&full).unwrap_or(full).to_string_lossy().replace('\\', "/");
            }
        }
        let name = Path::new(rel.trim_start_matches("lib:")).file_stem().and_then(|n| n.to_str()).unwrap_or("model");
        let u = Arc::new(Used {
            name: name.to_string(),
            unit,
            shift,
            parts: sc.parts.into_iter().map(Arc::new).collect(),
            humans: sc.humans,
            creatures: sc.creatures,
            motion: sc.motion,
        });
        self.models.insert(id, u.clone());
        Ok(u)
    }
}

/// The box around a model: from the numbers where they are exact, else from its mesh
/// (`rough`: only from the numbers).
fn bounds(sc: &Scene, unit: f32, rough: bool) -> Aabb {
    // boxes along the axes and upright round shapes reach exactly as far as written
    let plain = |b: &Body| {
        let line = |r: &[f32; 3]| r.iter().filter(|x| x.abs() > 1e-6).count() == 1;
        let round = match b.prim {
            Prim::Box { .. } | Prim::Plane { .. } => false,
            Prim::Sphere { .. } | Prim::Cyl { .. } | Prim::Cone { .. } | Prim::Capsule { .. } | Prim::Tube { .. } => {
                true
            }
            _ => return false,
        };
        let stands = |x: &Xf| x.m.iter().all(line) && (!round || x.m[1][1].abs() > 1e-6);
        b.taper == 1.0 && b.subd == 0 && b.copies.iter().all(stands)
    };
    let (mut all, mut hard) = (Aabb::EMPTY, Vec::new());
    for p in &sc.parts {
        if !rough && (p.is_sdf() || !p.bodies.iter().all(plain)) {
            hard.push(p.clone());
            continue;
        }
        for b in p.bodies.iter().filter(|b| b.op == Op::Add) {
            let lb = b.prim.local_bounds();
            all = b.copies.iter().fold(all, |a, c| a.union(&lb.transform(c)));
        }
    }
    for (groups, _) in crate::store::items::parts(&hard, unit, MeshOpts::default(), &vec![None; hard.len()]) {
        all = groups.iter().fold(all, |a, g| a.union(&g.1.bounds()));
    }
    let tall = |at: V3, h: f32| Aabb { min: at, max: at + v3(0.0, h, 0.0) };
    all = sc.humans.iter().fold(all, |a, h| a.union(&tall(h.at, h.height)));
    all = sc.creatures.iter().fold(all, |a, c| a.union(&tall(c.at, crate::creature::real_length(c) * 0.4)));
    if all.is_empty() { Aabb { min: V3::ZERO, max: V3::ZERO } } else { all }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{Model, mesh_scene};

    const CHAIR: &str = "part seat mat=oak\n  box 0.4 0.04 0.4 at 0 0.55 0\npart back parent=seat mat=red\n  box 0.4 0.3 0.04 at 0 0.7 -0.18\n  - cyl 0.05 1 at 0 0.7 -0.2 rot 90 0 0\npart legs mat=oak\n  box 0.04 0.44 0.04 at 0.16 0.32 0.16 mirror xz\n";

    fn model(src: &str) -> Model {
        let files = |p: &Path| -> std::io::Result<String> {
            match p.to_str() {
                Some("chair.forge") => Ok(CHAIR.to_string()),
                Some("row.forge") => Ok("use \"chair\" rep 2 1 0 0\n".to_string()),
                Some("anna.forge") => Ok("human anna height=1.6 at=0,0,1\n".to_string()),
                _ => Err(ErrorKind::NotFound.into()),
            }
        };
        let p = parse("t.forge", src, &files, false);
        assert!(p.diags.is_empty(), "{src}: {:?}", p.diags);
        let mut d = Vec::new();
        let m = mesh_scene(&p.scene, &mut d);
        assert!(d.is_empty(), "{d:?}");
        m
    }

    fn near(a: V3, b: V3) -> bool {
        (a - b).len() < 1e-3
    }

    #[test]
    fn a_used_model_stands_on_its_own_ground() {
        let one = model(CHAIR);
        let s = one.bounds.size();
        // the lowest point of the chair is 0.1 above zero in its own file
        let m = model("origin keep\nuse \"chair\" at 2 1 0 scale 2\n");
        assert!(near(m.bounds.min, v3(2.0 - s.x, 1.0, -s.z)), "{:?}", m.bounds);
        assert!(near(m.bounds.size(), s * 2.0), "{:?}", m.bounds);
        assert_eq!(m.tri_count(), one.tri_count(), "bigger, not finer");
        let names: Vec<&str> = m.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["chair_seat", "chair_back", "chair_legs"]);
        assert_eq!(m.nodes[1].parent, Some(0));
        assert!(m.nodes.iter().all(|n| n.closed));
    }

    #[test]
    fn copies_turns_and_mirrors_are_closed_and_outward() {
        let one = model(CHAIR);
        let vol = |m: &Model| {
            let v = |t: &[u32], p: &[V3]| {
                let [a, b, c] = [0, 1, 2].map(|i| p[t[i] as usize].arr().map(f64::from));
                a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
            };
            let of = |m: &crate::mesh::Mesh| m.idx.chunks_exact(3).map(|t| v(t, &m.pos)).sum::<f64>();
            m.world_prims().iter().map(|(_, m)| of(m)).sum::<f64>() / 6.0
        };
        let m = model("use \"chair\" at 1 0 0.5 rot 0 30 0 mirror x\nuse \"row\" at 0 0 4\n");
        assert_eq!(m.nodes.len(), 12);
        assert_eq!(m.tri_count(), 4 * one.tri_count());
        assert!((vol(&m) - 4.0 * vol(&one)).abs() < 1e-3 * vol(&m), "{} {}", vol(&m), vol(&one));
        assert!(m.nodes.iter().any(|n| n.name == "row_chair_2_legs"), "{:?}", m.nodes.last().map(|n| &n.name));
        assert_eq!(m.mats.len(), 2);
    }

    #[test]
    fn a_used_model_takes_another_material() {
        let m = model("use \"chair\" mat=gold\nuse \"chair\" at 1 0 0\n");
        let mat = |i: usize| m.mats[m.nodes[i].prims[0].mat].key.clone();
        assert_eq!((mat(0), mat(1)), ("gold".to_string(), "gold".to_string()));
        assert_eq!(mat(3), "oak");
    }

    #[test]
    fn people_stay_upright_and_turn_with_the_group() {
        let files = |p: &Path| -> std::io::Result<String> {
            match p.to_str() {
                Some("anna.forge") => Ok("human anna height=1.6 at=0,0,1 turn=10\n".to_string()),
                _ => Err(ErrorKind::NotFound.into()),
            }
        };
        let p = parse("t.forge", "use \"anna\" at 2 0 0 rot 0 90 0\n", &files, false);
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        let h = &p.scene.humans[0];
        assert!(near(h.at, v3(3.0, 0.0, 0.0)) && (h.turn - 100.0).abs() < 1e-3, "{:?} {}", h.at, h.turn);
        assert_eq!((h.name.as_str(), h.height), ("anna", 1.6));
    }

    #[test]
    fn a_style_reaches_used_models_and_check_reads_them_too() {
        let m = model("style lowpoly\nuse \"chair\"  at 1 0 0\n");
        assert_eq!(m.nodes.len(), 3);
        let files = |_: &Path| -> std::io::Result<String> { Ok(CHAIR.to_string()) };
        let p = parse("t.forge", "use \"chair\" at 1 0 0 round 0.01\n", &files, true);
        assert_eq!(p.scene.parts.len(), 3);
        assert!(p.diags.len() == 1 && !p.diags[0].is_error(), "{:?}", p.diags);
    }
}
