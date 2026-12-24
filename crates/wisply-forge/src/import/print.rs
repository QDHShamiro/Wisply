//! Files of the 3D-printing world: STL (binary and text) and 3MF. Both are Z-up; they become
//! metres and Y-up, the way back from `export::stl::to_print`. The files come from anywhere, so
//! every number is checked: a broken file gives an error, never a crash.

use super::{ImpFile, ImpMesh, MAX_TRIS};
use crate::export::zip::Zip;
use crate::math::{FastMap, V3, v3};
use crate::mesh::Raw;
use std::collections::HashMap;
use std::rc::Rc;

/// Objects of a 3MF after all copies.
const MAX_COPIES: usize = 100_000;
/// Meshes after splitting the objects by colour.
const MAX_MESHES: usize = 100_000;
/// Parts of parts of parts ...
const MAX_DEPTH: usize = 32;

/// `k`: metres per unit of the file.
fn from_print(p: [f64; 3], k: f64) -> V3 {
    // + 0.0 turns -0 into 0
    v3((p[0] * k) as f32, (p[2] * k) as f32, (-p[1] * k) as f32 + 0.0)
}

/// Points into a mesh, equal ones only once (STL repeats every point for every triangle).
#[derive(Default)]
struct Points {
    raw: Raw,
    seen: FastMap<[u32; 3], u32>,
}

impl Points {
    fn add(&mut self, p: V3) -> u32 {
        let key = [p.x + 0.0, p.y + 0.0, p.z + 0.0].map(f32::to_bits);
        *self.seen.entry(key).or_insert_with(|| {
            self.raw.pos.push(p);
            self.raw.pos.len() as u32 - 1
        })
    }
}

/// STL. It has no unit: read as millimetres ([`ImpFile::unit`]).
pub fn read_stl(b: &[u8]) -> Result<ImpFile, String> {
    let n = b.get(80..84).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize);
    let need = n.map(|n| 84 + n as u64 * 50);
    // some programs start binary files with "solid" too
    let head = String::from_utf8_lossy(&b[..b.len().min(1024)]).to_ascii_lowercase();
    let text = head.trim_start_matches(|c: char| c == '\u{feff}' || c.is_whitespace()).starts_with("solid")
        && (head.contains("facet") || head.contains("endsolid"));
    let mut f = ImpFile { unit: Some(0.001), print: true, ..Default::default() };
    if need != Some(b.len() as u64) && text {
        read_text(&String::from_utf8_lossy(b), &mut f)?;
    } else {
        let (Some(n), Some(need)) = (n, need) else { return Err("not an STL file (too short)".into()) };
        if (b.len() as u64) < need {
            return Err(format!("cut off STL: {n} triangles announced, {} there", (b.len() - 84) / 50));
        }
        if n > MAX_TRIS {
            return Err(format!("{n} triangles are too many (at most {MAX_TRIS})"));
        }
        let mut p = Points::default();
        for t in b[84..84 + n * 50].chunks_exact(50) {
            let x = |i: usize| f32::from_le_bytes([t[i], t[i + 1], t[i + 2], t[i + 3]]) as f64;
            let c = |i: usize| from_print([x(i), x(i + 4), x(i + 8)], 0.001);
            let t = [p.add(c(12)), p.add(c(24)), p.add(c(36))];
            p.raw.tri.push(t);
        }
        push(&mut f, String::new(), p);
    }
    if f.meshes.is_empty() {
        return Err("no triangles in the STL file".into());
    }
    f.no_mat = f.meshes.len();
    Ok(f)
}

fn push(f: &mut ImpFile, name: String, p: Points) {
    if !p.raw.tri.is_empty() {
        f.meshes.push(ImpMesh { name, raw: p.raw, object: f.meshes.len(), ..Default::default() });
    }
}

/// `solid NAME / facet normal .. / outer loop / vertex x y z ... / endloop / endfacet / endsolid`
fn read_text(s: &str, f: &mut ImpFile) -> Result<(), String> {
    let (mut p, mut name, mut ring) = (Points::default(), String::new(), Vec::new());
    for (no, line) in s.lines().enumerate() {
        let mut w = line.split_ascii_whitespace();
        let Some(k) = w.next() else { continue };
        if k.eq_ignore_ascii_case("vertex") {
            let mut num = || w.next().and_then(|x| x.parse::<f64>().ok());
            let (Some(x), Some(y), Some(z)) = (num(), num(), num()) else {
                return Err(format!("line {}: vertex needs three numbers", no + 1));
            };
            ring.push(p.add(from_print([x, y, z], 0.001)));
        } else if k.eq_ignore_ascii_case("endloop") {
            for i in 2..ring.len() {
                p.raw.tri.push([ring[0], ring[i - 1], ring[i]]);
            }
            ring.clear();
        } else if k.eq_ignore_ascii_case("solid") {
            push(f, std::mem::take(&mut name), std::mem::take(&mut p));
            name = w.collect::<Vec<_>>().join(" ");
        }
    }
    if !ring.is_empty() {
        return Err("cut off STL: the last triangle is not finished".into());
    }
    push(f, name, p);
    Ok(())
}

// ---------------------------------------------------------------------------------------- XML

struct Tag<'a> {
    /// without the `m:` in front
    name: &'a str,
    attrs: &'a str,
    close: bool,
    /// `<tag/>`
    empty: bool,
}

/// The tags of an XML text one after the other (3MF keeps nothing important between them).
struct Tags<'a> {
    s: &'a str,
}

impl<'a> Tags<'a> {
    fn next(&mut self) -> Result<Option<Tag<'a>>, String> {
        let cut = || "cut off XML in the 3MF file".to_string();
        loop {
            let Some(i) = self.s.find('<') else { return Ok(None) };
            let s = &self.s[i..];
            let skip = |open: usize, end: &str| s[open..].find(end).map(|e| &s[open + e + end.len()..]).ok_or_else(cut);
            if s.starts_with("<!--") {
                self.s = skip(4, "-->")?;
            } else if s.starts_with("<![CDATA[") {
                self.s = skip(9, "]]>")?;
            } else if s.starts_with("<?") {
                self.s = skip(2, "?>")?;
            } else if s.starts_with("<!") {
                return Err("a document type is not allowed in 3MF".into());
            } else {
                let mut quote = 0u8;
                let end = s.bytes().position(|c| {
                    if quote != 0 {
                        quote = if c == quote { 0 } else { quote };
                        false
                    } else {
                        quote = if c == b'"' || c == b'\'' { c } else { 0 };
                        c == b'>'
                    }
                });
                let end = end.ok_or_else(cut)?;
                self.s = &s[end + 1..];
                let t = &s[1..end];
                let (t, close) = t.strip_prefix('/').map_or((t, false), |t| (t, true));
                let (t, empty) = t.strip_suffix('/').map_or((t, false), |t| (t, true));
                let (name, attrs) = t.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((t, ""));
                return Ok(Some(Tag { name: name.rsplit(':').next().unwrap_or(name), attrs, close, empty }));
            }
        }
    }
}

/// `key="value"` pairs.
struct Attrs<'a>(&'a str);

impl<'a> Iterator for Attrs<'a> {
    type Item = (&'a str, &'a str);
    fn next(&mut self) -> Option<Self::Item> {
        let (key, rest) = self.0.split_once('=')?;
        let rest = rest.trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let (v, rest) = rest[1..].split_once(quote)?;
        self.0 = rest;
        Some((key.trim(), v))
    }
}

impl<'a> Tag<'a> {
    fn get(&self, key: &str) -> Option<&'a str> {
        Attrs(self.attrs).find(|(k, _)| *k == key).map(|(_, v)| v)
    }
    fn id(&self, key: &str) -> Result<u32, String> {
        let v = self.get(key).ok_or_else(|| format!("3MF: {} without {key}", self.name))?;
        v.trim().parse().map_err(|_| format!("3MF: bad {key}=\"{v}\""))
    }
    /// The model file an object is in, when it is another one (`p:path`, used by many slicers).
    fn path(&self) -> Option<String> {
        Attrs(self.attrs).find(|(k, _)| *k == "path" || k.ends_with(":path")).map(|(_, v)| part_name(v))
    }
}

fn text(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        rest = &rest[i..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let c = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => {
                let n = n.strip_prefix('#')?;
                let v = n.strip_prefix('x').map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok());
                v.and_then(char::from_u32)
            }
        });
        match (c, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// Part names of the package do not care about case and may start with a slash.
fn part_name(s: &str) -> String {
    text(s).trim_start_matches('/').to_ascii_lowercase()
}

// ---------------------------------------------------------------------------------------- 3MF

/// Rows of the 4x3 matrix of 3MF: a point is a row in front of it.
type M43 = [[f64; 3]; 4];
const STAY: M43 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]];

fn matrix(t: &Tag) -> Result<M43, String> {
    let Some(s) = t.get("transform") else { return Ok(STAY) };
    let v: Vec<f64> = s.split_ascii_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() != 12 || v.iter().any(|x: &f64| !x.is_finite()) {
        return Err(format!("3MF: transform needs 12 numbers, got \"{}\"", s.chars().take(60).collect::<String>()));
    }
    Ok(std::array::from_fn(|r| std::array::from_fn(|c| v[r * 3 + c])))
}

fn apply(m: &M43, p: [f64; 3], w: f64) -> [f64; 3] {
    std::array::from_fn(|c| p[0] * m[0][c] + p[1] * m[1][c] + p[2] * m[2][c] + w * m[3][c])
}

/// First `a`, then `b`.
fn chain(a: &M43, b: &M43) -> M43 {
    std::array::from_fn(|r| apply(b, a[r], if r == 3 { 1.0 } else { 0.0 }))
}

fn mirrors(m: &M43) -> bool {
    let [a, b, c, _] = m;
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]) < 0.0
}

/// No colour given.
const PLAIN: (u32, u32) = (u32::MAX, u32::MAX);

/// An object somewhere in the package, put into place.
struct Put {
    /// another model file of the package
    path: Option<String>,
    id: u32,
    m: M43,
}

#[derive(Default)]
struct Object {
    name: String,
    /// support and other helpers are no part of the model
    helper: bool,
    pos: Vec<[f64; 3]>,
    /// corners and colour (index into `ModelPart::looks`)
    tri: Vec<([u32; 3], u32)>,
    parts: Vec<Put>,
}

/// One `.model` file of the package.
#[derive(Default)]
struct ModelPart {
    /// metres per unit
    unit: f64,
    objects: HashMap<u32, Object>,
    build: Vec<Put>,
    /// colour groups: name and sRGB colour
    groups: HashMap<u32, Vec<(String, [f32; 3])>>,
    /// used (group, index) pairs
    looks: Rc<Vec<(u32, u32)>>,
}

/// `#RRGGBB` or `#RRGGBBAA`
fn color(s: &str) -> Option<[f32; 3]> {
    let h = s.trim().strip_prefix('#').filter(|h| h.is_ascii() && h.len() >= 6)?;
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| v as f32 / 255.0);
    Some([c(0)?, c(2)?, c(4)?])
}

fn model_part(s: &str) -> Result<ModelPart, String> {
    let mut out = ModelPart { unit: 0.001, ..Default::default() };
    let mut look_of: HashMap<(u32, u32), u32> = HashMap::new();
    let mut looks = Vec::new();
    let mut look = |k: (u32, u32)| {
        *look_of.entry(k).or_insert_with(|| {
            looks.push(k);
            looks.len() as u32 - 1
        })
    };
    let mut cur: Option<(u32, Object)> = None;
    // colour of the object, and of its last triangle (long runs share one)
    let (mut own, mut last) = (PLAIN, (PLAIN, look(PLAIN)));
    let mut group = 0;
    let mut tags = Tags { s };
    while let Some(t) = tags.next()? {
        match (t.name, t.close, &mut cur) {
            ("vertex", false, Some((_, o))) => {
                let mut p = [f64::NAN; 3];
                for (k, v) in Attrs(t.attrs) {
                    if let Some(i) = ["x", "y", "z"].iter().position(|a| *a == k) {
                        p[i] = v.trim().parse().unwrap_or(f64::NAN);
                    }
                }
                if p.iter().any(|x| !x.is_finite()) {
                    return Err(format!("3MF: bad vertex {}", t.attrs.chars().take(60).collect::<String>()));
                }
                o.pos.push(p);
            }
            ("triangle", false, Some((_, o))) => {
                let (mut v, mut k) = ([u32::MAX; 3], own);
                for (a, x) in Attrs(t.attrs) {
                    let n = || x.trim().parse::<u32>().unwrap_or(u32::MAX);
                    match a {
                        "v1" => v[0] = n(),
                        "v2" => v[1] = n(),
                        "v3" => v[2] = n(),
                        "pid" => k.0 = n(),
                        "p1" => k.1 = n(),
                        _ => {}
                    }
                }
                if v.iter().any(|i| *i as usize >= o.pos.len()) {
                    return Err(format!("3MF: triangle {} points to a missing vertex", o.tri.len()));
                }
                if last.0 != k {
                    last = (k, look(k));
                }
                o.tri.push((v, last.1));
            }
            ("component", false, Some((_, o))) => {
                o.parts.push(Put { path: t.path(), id: t.id("objectid")?, m: matrix(&t)? });
            }
            ("object", false, _) => {
                let id = t.id("id")?;
                let kind = t.get("type").unwrap_or("model");
                let helper = matches!(kind, "support" | "solidsupport" | "other");
                let of = |k: &str| t.get(k).and_then(|v| v.trim().parse().ok()).unwrap_or(u32::MAX);
                own = (of("pid"), of("pindex"));
                let name = text(t.get("name").unwrap_or("")).chars().take(100).collect();
                let o = Object { name, helper, ..Default::default() };
                if t.empty {
                    out.objects.insert(id, o);
                } else {
                    cur = Some((id, o));
                }
            }
            ("object", true, _) => {
                if let Some((id, o)) = cur.take() {
                    out.objects.insert(id, o);
                }
            }
            ("item", false, None) => out.build.push(Put { path: t.path(), id: t.id("objectid")?, m: matrix(&t)? }),
            ("basematerials" | "colorgroup", false, None) => {
                group = t.id("id")?;
                out.groups.insert(group, Vec::new());
            }
            ("base" | "color", false, None) => {
                let c = t.get("displaycolor").or(t.get("color")).unwrap_or("");
                let name = t.get("name").map(text).filter(|n| !n.is_empty()).unwrap_or_else(|| c.to_string());
                if let Some(g) = out.groups.get_mut(&group) {
                    g.push((name, color(c).unwrap_or([0.7; 3])));
                }
            }
            ("model", false, None) => {
                out.unit = match t.get("unit").unwrap_or("millimeter") {
                    "micron" => 1e-6,
                    "millimeter" => 1e-3,
                    "centimeter" => 1e-2,
                    "inch" => 0.0254,
                    "foot" => 0.3048,
                    "meter" => 1.0,
                    u => return Err(format!("3MF: unknown unit \"{}\"", u.chars().take(30).collect::<String>())),
                };
            }
            _ => {}
        }
    }
    if cur.is_some() {
        return Err("cut off XML in the 3MF file".into());
    }
    out.looks = Rc::new(looks);
    Ok(out)
}

struct Package {
    parts: HashMap<String, ModelPart>,
    unit: f64,
    out: ImpFile,
    /// colour in the package -> material of `out`
    mats: HashMap<(String, u32, u32), usize>,
    copies: usize,
    tris: usize,
}

impl Package {
    /// An object with everything in it. A part without a name has the name of what it is in.
    fn put(&mut self, path: &str, p: &Put, m: &M43, name: &str, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("3MF: parts nest too deep (a loop?)".into());
        }
        self.copies += 1;
        if self.copies > MAX_COPIES {
            return Err(format!("3MF: more than {MAX_COPIES} objects"));
        }
        let path = p.path.as_deref().unwrap_or(path);
        // out of the map while it is read, so a part that is in itself is not found again
        let part = self.parts.get_mut(path).ok_or_else(|| format!("3MF: {path} is missing"))?;
        let looks = part.looks.clone();
        let Some(o) = part.objects.remove(&p.id) else {
            return Err(format!("3MF: object {} is missing or part of itself", p.id));
        };
        let m = chain(&p.m, m);
        let name = if o.name.is_empty() { name } else { &o.name };
        let done = if o.helper { Ok(()) } else { self.fill(path, &o, &looks, &m, name, depth) };
        if let Some(part) = self.parts.get_mut(path) {
            part.objects.insert(p.id, o);
        }
        done
    }

    fn fill(
        &mut self,
        path: &str,
        o: &Object,
        looks: &[(u32, u32)],
        m: &M43,
        name: &str,
        depth: usize,
    ) -> Result<(), String> {
        // points without triangles cost memory too
        self.tris += o.tri.len().max(o.pos.len() / 3);
        if self.tris > MAX_TRIS {
            return Err(format!("3MF: more than {MAX_TRIS} triangles"));
        }
        let object = self.out.meshes.last().map_or(0, |l| l.object + 1);
        // one mesh per colour, in the order they appear
        let mut of_look: HashMap<u32, usize> = HashMap::new();
        let mut meshes: Vec<ImpMesh> = Vec::new();
        // where a point is: in the mesh that used it last, and in the ones before
        let mut here = vec![(usize::MAX, 0u32); o.pos.len()];
        let mut before: FastMap<(usize, u32), u32> = FastMap::default();
        let flip = mirrors(m);
        for (t, look) in &o.tri {
            let i = *of_look.entry(*look).or_insert_with(|| {
                let mat = looks.get(*look as usize).and_then(|k| self.mat(path, *k));
                meshes.push(ImpMesh { name: name.to_string(), mat, object, ..Default::default() });
                meshes.len() - 1
            });
            let raw = &mut meshes[i].raw;
            let mut t = t.map(|v| {
                let last = &mut here[v as usize];
                if last.0 != i {
                    let known = if last.0 == usize::MAX {
                        None
                    } else {
                        before.insert((last.0, v), last.1);
                        before.get(&(i, v)).copied()
                    };
                    let at = known.unwrap_or_else(|| {
                        raw.pos.push(from_print(apply(m, o.pos[v as usize], 1.0), self.unit));
                        raw.pos.len() as u32 - 1
                    });
                    *last = (i, at);
                }
                last.1
            });
            if flip {
                t.swap(1, 2);
            }
            raw.tri.push(t);
        }
        self.out.no_mat += meshes.iter().filter(|x| x.mat.is_none()).count();
        self.out.meshes.append(&mut meshes);
        if self.out.meshes.len() > MAX_MESHES {
            return Err(format!("3MF: more than {MAX_MESHES} parts of one colour"));
        }
        for p in &o.parts {
            self.put(path, p, m, name, depth + 1)?;
        }
        Ok(())
    }

    fn mat(&mut self, path: &str, (group, i): (u32, u32)) -> Option<usize> {
        let (name, c) = self.parts.get(path)?.groups.get(&group)?.get(i as usize)?.clone();
        let f = &mut self.out;
        Some(*self.mats.entry((path.to_string(), group, i)).or_insert_with(|| {
            f.mats.push(name);
            f.colors.push(c);
            f.mats.len() - 1
        }))
    }
}

/// 3MF: units, parts in parts with their places, colours per part or triangle, models in several files.
pub fn read_3mf(b: &[u8]) -> Result<ImpFile, String> {
    let zip = Zip::open(b)?;
    let xml = |name: &str| -> Result<Option<String>, String> {
        let text = |d| String::from_utf8(d).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
        Ok(zip.get(name)?.map(text))
    };
    let mut start = "3d/3dmodel.model".to_string();
    if let Some(rels) = xml("_rels/.rels")? {
        let mut tags = Tags { s: &rels };
        while let Some(t) = tags.next()? {
            if t.name == "Relationship" && t.get("Type").is_some_and(|k| k.ends_with("/3dmodel")) {
                start = t.get("Target").map(part_name).unwrap_or(start);
                break;
            }
        }
    }
    let mut parts: HashMap<String, ModelPart> = HashMap::new();
    let mut todo = vec![start.clone()];
    while let Some(p) = todo.pop() {
        if parts.contains_key(&p) {
            continue;
        }
        let s = xml(&p)?.ok_or_else(|| format!("3MF: {p} is missing"))?;
        let m = model_part(&s)?;
        let puts = m.objects.values().flat_map(|o| &o.parts).chain(&m.build);
        todo.extend(puts.filter_map(|x| x.path.clone()));
        parts.insert(p, m);
    }
    let (unit, build) = parts.get_mut(&start).map(|m| (m.unit, std::mem::take(&mut m.build))).unwrap_or_default();
    let mut k = Package {
        parts,
        unit,
        out: ImpFile { print: true, ..Default::default() },
        mats: HashMap::new(),
        copies: 0,
        tris: 0,
    };
    for item in &build {
        k.put(&start, item, &STAY, "", 0)?;
    }
    if k.out.meshes.is_empty() {
        return Err("no triangles in the 3MF file".into());
    }
    Ok(k.out)
}
