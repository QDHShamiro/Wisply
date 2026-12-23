//! STEP reader and checker: works from the file text only (it shares nothing with the writer).
//! Every reference resolves, every edge of a closed shell is used once in each direction, all
//! curves lie on their surfaces, every face has its material on the left, and the volume comes
//! from the surfaces themselves (divergence theorem in their parameter space).

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::path::Path;

type P = [f64; 3];

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P, s: f64) -> P {
    a.map(|x| x * s)
}
fn sub(a: P, b: P) -> P {
    add(a, mul(b, -1.0))
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: P) -> f64 {
    dot(a, a).sqrt()
}

/// A value of the file.
#[derive(Clone, Debug)]
enum Val {
    Ref(usize),
    Num(f64),
    Text(String),
    /// `.T.`, `$`, `*`
    Word(String),
    List(Vec<Val>),
    /// `NAME(...)`
    Typed(String, Vec<Val>),
}

struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
}

impl Lexer<'_> {
    fn ws(&mut self) {
        loop {
            while self.b.get(self.i).is_some_and(u8::is_ascii_whitespace) {
                self.i += 1;
            }
            if !self.b[self.i.min(self.b.len())..].starts_with(b"/*") {
                return;
            }
            let end = self.b[self.i..].windows(2).position(|w| w == b"*/");
            self.i = end.map_or(self.b.len(), |e| self.i + e + 2);
        }
    }
    fn peek(&mut self) -> u8 {
        self.ws();
        self.b.get(self.i).copied().unwrap_or(0)
    }
    fn eat(&mut self, c: u8) -> Result<(), String> {
        if self.peek() != c {
            return Err(format!("expected '{}' at byte {}", c as char, self.i));
        }
        self.i += 1;
        Ok(())
    }
    fn take(&mut self, ok: impl Fn(u8) -> bool) -> String {
        let s = self.i;
        while self.b.get(self.i).is_some_and(|c| ok(*c)) {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.b[s..self.i]).into_owned()
    }
    fn list(&mut self, depth: usize) -> Result<Vec<Val>, String> {
        if depth > 32 {
            return Err("lists nested too deep".into());
        }
        self.eat(b'(')?;
        let mut v = Vec::new();
        if self.peek() == b')' {
            self.i += 1;
            return Ok(v);
        }
        loop {
            v.push(self.val(depth)?);
            match self.peek() {
                b',' => self.i += 1,
                _ => {
                    self.eat(b')')?;
                    return Ok(v);
                }
            }
        }
    }
    fn val(&mut self, depth: usize) -> Result<Val, String> {
        let at = self.i;
        Ok(match self.peek() {
            b'#' => {
                self.i += 1;
                Val::Ref(self.take(|c| c.is_ascii_digit()).parse().map_err(|_| format!("bad reference at byte {at}"))?)
            }
            b'\'' => {
                let mut s = String::new();
                loop {
                    self.i += 1;
                    s += &self.take(|c| c != b'\'');
                    if self.b.get(self.i).is_none() {
                        return Err("text without end".into());
                    }
                    self.i += 1;
                    if self.b.get(self.i) != Some(&b'\'') {
                        return Ok(Val::Text(s));
                    }
                    s.push('\'');
                }
            }
            b'(' => Val::List(self.list(depth + 1)?),
            b'.' => {
                self.i += 1;
                let w = self.take(|c| c != b'.');
                self.eat(b'.')?;
                Val::Word(w)
            }
            c @ (b'$' | b'*') => {
                self.i += 1;
                Val::Word((c as char).into())
            }
            c if c.is_ascii_alphabetic() => {
                let n = self.take(|c| c.is_ascii_alphanumeric() || c == b'_');
                Val::Typed(n, self.list(depth + 1)?)
            }
            _ => {
                let n = self.take(|c| matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E'));
                match n.parse::<f64>() {
                    Ok(x) if x.is_finite() => Val::Num(x),
                    _ => return Err(format!("bad value at byte {at}")),
                }
            }
        })
    }
}

type Entity = Vec<(String, Vec<Val>)>;

/// All entities of the DATA section (a complex entity has several types).
fn parse(b: &[u8]) -> Result<HashMap<usize, Entity>, String> {
    if !b.trim_ascii_start().starts_with(b"ISO-10303-21") {
        return Err("not a STEP file (no ISO-10303-21 header)".into());
    }
    let start = b.windows(5).position(|w| w == b"DATA;").ok_or("no DATA section")?;
    let mut lx = Lexer { b, i: start + 5 };
    let mut map = HashMap::new();
    while lx.peek() == b'#' {
        lx.i += 1;
        let id: usize = lx.take(|c| c.is_ascii_digit()).parse().map_err(|_| "bad entity number".to_string())?;
        lx.eat(b'=')?;
        let mut e = Entity::new();
        let many = lx.peek() == b'(';
        if many {
            lx.i += 1;
        }
        loop {
            match lx.val(0)? {
                Val::Typed(n, v) => e.push((n, v)),
                _ => return Err(format!("#{id} is no entity")),
            }
            if !many || lx.peek() == b')' {
                break;
            }
        }
        if many {
            lx.eat(b')')?;
        }
        lx.eat(b';')?;
        if map.insert(id, e).is_some() {
            return Err(format!("#{id} is there twice"));
        }
    }
    let end = &b[lx.i.min(b.len())..];
    if !end.starts_with(b"ENDSEC;") {
        return Err(format!("the data stops at byte {}", lx.i));
    }
    Ok(map)
}

struct Axis {
    o: P,
    x: P,
    y: P,
    z: P,
}

enum Surface {
    Plane,
    Cyl(f64),
    Cone(f64, f64),
    Sphere(f64),
    Torus(f64, f64),
}

/// What the file holds and what is wrong with it.
#[derive(Clone, Debug, Default)]
pub struct Check {
    /// products that have a shape
    pub parts: Vec<String>,
    pub solids: usize,
    /// surfaces that are not closed
    pub open: usize,
    pub faces: usize,
    /// faces with a curved surface
    pub round: usize,
    /// mm3, cavities taken off
    pub volume: f64,
    pub min: P,
    pub max: P,
    /// colours of solids and faces
    pub colors: usize,
    pub problems: Vec<String>,
}

struct File {
    e: HashMap<usize, Entity>,
}

type Res<T> = Result<T, String>;

impl File {
    fn get(&self, id: usize, name: &str) -> Res<&[Val]> {
        let e = self.e.get(&id).ok_or_else(|| format!("#{id} is missing"))?;
        let t = e.iter().find(|t| t.0 == name).ok_or_else(|| format!("#{id} is no {name}"))?;
        Ok(&t.1)
    }
    fn kind(&self, id: usize) -> &str {
        self.e.get(&id).and_then(|e| e.first()).map_or("", |t| t.0.as_str())
    }
    fn point(&self, id: usize, name: &str) -> Res<P> {
        match self.get(id, name)?.get(1) {
            Some(Val::List(v)) if v.len() == 3 => {
                let mut p = [0.0; 3];
                for (k, x) in v.iter().enumerate() {
                    p[k] = num(Some(x))?;
                }
                Ok(p)
            }
            _ => Err(format!("#{id} is no 3D point")),
        }
    }
    fn axis(&self, id: usize) -> Res<Axis> {
        let a = self.get(id, "AXIS2_PLACEMENT_3D")?;
        let z = self.point(re(a.get(2))?, "DIRECTION")?;
        let x = self.point(re(a.get(3))?, "DIRECTION")?;
        if (len(z) - 1.0).abs() > 1e-6 || (len(x) - 1.0).abs() > 1e-6 || dot(x, z).abs() > 1e-6 {
            return Err(format!("#{id}: axes are not square"));
        }
        Ok(Axis { o: self.point(re(a.get(1))?, "CARTESIAN_POINT")?, x, y: cross(z, x), z })
    }
    fn surface(&self, id: usize) -> Res<(Axis, Surface)> {
        let n = self.kind(id);
        let a = self.get(id, n)?;
        let s = match n {
            "PLANE" => Surface::Plane,
            "CYLINDRICAL_SURFACE" => Surface::Cyl(num(a.get(2))?),
            "CONICAL_SURFACE" => Surface::Cone(num(a.get(2))?, num(a.get(3))?),
            "SPHERICAL_SURFACE" => Surface::Sphere(num(a.get(2))?),
            "TOROIDAL_SURFACE" => Surface::Torus(num(a.get(2))?, num(a.get(3))?),
            _ => return Err(format!("#{id}: surface {n} is not supported here")),
        };
        Ok((self.axis(re(a.get(1))?)?, s))
    }
    /// Points along an EDGE_CURVE from its first to its second vertex.
    fn edge(&self, id: usize) -> Res<Vec<P>> {
        let a = self.get(id, "EDGE_CURVE")?;
        let vertex = |v: Option<&Val>| -> Res<P> {
            self.point(re(self.get(re(v)?, "VERTEX_POINT")?.get(1))?, "CARTESIAN_POINT")
        };
        let (p, q) = (vertex(a.get(1))?, vertex(a.get(2))?);
        let c = re(a.get(3))?;
        let pts = match self.kind(c) {
            "LINE" => {
                let l = self.get(c, "LINE")?;
                let o = self.point(re(l.get(1))?, "CARTESIAN_POINT")?;
                let d = self.point(re(self.get(re(l.get(2))?, "VECTOR")?.get(1))?, "DIRECTION")?;
                let off = |p: P| len(sub(sub(p, o), mul(d, dot(sub(p, o), d))));
                if off(p) > 2e-3 || off(q) > 2e-3 || dot(sub(q, p), d) <= 0.0 {
                    return Err(format!("#{id}: the line misses its corners"));
                }
                vec![p, q]
            }
            "CIRCLE" => {
                let l = self.get(c, "CIRCLE")?;
                let (x, r) = (self.axis(re(l.get(1))?)?, num(l.get(2))?);
                let ang = |p: P| dot(sub(p, x.o), x.y).atan2(dot(sub(p, x.o), x.x));
                let at = |t: f64| add(x.o, add(mul(x.x, r * t.cos()), mul(x.y, r * t.sin())));
                let (s, mut e) = (ang(p), ang(q));
                if len(sub(at(s), p)) > 2e-3 || len(sub(at(e), q)) > 2e-3 {
                    return Err(format!("#{id}: the circle misses its corners"));
                }
                while e <= s + 1e-9 {
                    e += TAU;
                }
                let n = ((e - s) / (PI / 90.0)).ceil().max(1.0) as usize;
                (0..=n).map(|i| at(s + (e - s) * i as f64 / n as f64)).collect()
            }
            k => return Err(format!("#{id}: curve {k} is not supported here")),
        };
        Ok(pts)
    }
}

fn re(v: Option<&Val>) -> Res<usize> {
    match v {
        Some(Val::Ref(i)) => Ok(*i),
        _ => Err("a reference is missing".into()),
    }
}
fn num(v: Option<&Val>) -> Res<f64> {
    match v {
        Some(Val::Num(x)) => Ok(*x),
        _ => Err("a number is missing".into()),
    }
}
fn list(v: Option<&Val>) -> Res<Vec<usize>> {
    match v {
        Some(Val::List(l)) => l.iter().map(|x| re(Some(x))).collect(),
        _ => Err("a list is missing".into()),
    }
}
fn yes(v: Option<&Val>) -> Res<bool> {
    match v {
        Some(Val::Word(w)) if w == "T" || w == "F" => Ok(w == "T"),
        _ => Err(".T. or .F. is missing".into()),
    }
}

impl Surface {
    /// Parameters of a point and its distance from the surface; `None` for u at a pole.
    fn uv(&self, a: &Axis, p: P) -> (Option<f64>, f64, f64) {
        let d = sub(p, a.o);
        let (x, y, z) = (dot(d, a.x), dot(d, a.y), dot(d, a.z));
        let r = x.hypot(y);
        let u = (r > 2e-3).then(|| y.atan2(x));
        match self {
            Surface::Plane => (Some(x), y, z.abs()),
            Surface::Cyl(q) => (u, z, (r - q).abs()),
            Surface::Cone(q, t) => (u, z, ((r - q - z * t.tan()) * t.cos()).abs()),
            Surface::Sphere(q) => (u, z.atan2(r), (r.hypot(z) - q).abs()),
            Surface::Torus(b, q) => (u, z.atan2(r - b), ((r - b).hypot(z) - q).abs()),
        }
    }
    fn at(&self, a: &Axis, u: f64, v: f64) -> P {
        let (r, z) = match self {
            Surface::Plane => return add(a.o, add(mul(a.x, u), mul(a.y, v))),
            Surface::Cyl(q) => (*q, v),
            Surface::Cone(q, t) => (q + v * t.tan(), v),
            Surface::Sphere(q) => (q * v.cos(), q * v.sin()),
            Surface::Torus(b, q) => (b + q * v.cos(), q * v.sin()),
        };
        add(a.o, add(add(mul(a.x, r * u.cos()), mul(a.y, r * u.sin())), mul(a.z, z)))
    }
    /// Integral over v from 0 of [1, p.n] times the area element at u.
    fn over_v(&self, a: &Axis, u: f64, v: f64) -> [f64; 2] {
        // the integrand is smooth: Gauss points on pieces of at most 15 degrees (or one piece)
        let pieces = match self {
            Surface::Sphere(_) | Surface::Torus(..) => (v.abs() / (PI / 12.0)).ceil().max(1.0) as usize,
            _ => 1,
        };
        let g = 0.6f64.sqrt();
        let h = v / pieces as f64;
        let mut s = [0.0; 2];
        for i in 0..pieces {
            for (t, w) in [(-g, 5.0 / 18.0), (0.0, 8.0 / 18.0), (g, 5.0 / 18.0)] {
                let vv = h * (i as f64 + 0.5 + t / 2.0);
                let e = mul(a.x, u.cos());
                let e = add(e, mul(a.y, u.sin()));
                let (n, area) = match self {
                    Surface::Plane => (a.z, 1.0),
                    Surface::Cyl(q) => (e, *q),
                    Surface::Cone(q, t) => (sub(e, mul(a.z, t.tan())), q + vv * t.tan()),
                    Surface::Sphere(q) => (add(mul(e, vv.cos()), mul(a.z, vv.sin())), q * q * vv.cos()),
                    Surface::Torus(b, q) => (add(mul(e, vv.cos()), mul(a.z, vv.sin())), (b + q * vv.cos()) * q),
                };
                s[0] += w * h * area * len(n);
                s[1] += w * h * area * dot(self.at(a, u, vv), n);
            }
        }
        s
    }
}

/// One loop in the parameter plane: closed, with the jumps at poles filled in.
fn unroll(s: &Surface, a: &Axis, pts: &[P], same: bool) -> Res<Vec<[f64; 2]>> {
    let near = |x: f64, to: f64| x - ((x - to) / TAU).round() * TAU;
    let wraps_v = matches!(s, Surface::Torus(..));
    let flat = matches!(s, Surface::Plane);
    let raw: Vec<(Option<f64>, f64, f64)> = pts.iter().map(|p| s.uv(a, *p)).collect();
    if let Some(d) = raw.iter().map(|r| r.2).find(|d| *d > 2e-3) {
        return Err(format!("an edge is {d:.4} mm off its surface"));
    }
    if flat {
        return Ok(raw.iter().map(|r| [r.0.unwrap_or(0.0), r.1]).collect());
    }
    // start behind a pole, so that a pole always sits between two known angles
    let n = raw.len();
    let first = (0..n).find(|i| raw[*i].0.is_some()).ok_or("a loop is only a point")?;
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(n + 4);
    let mut pole: Option<f64> = None;
    for k in 0..=n {
        let (u, v, _) = raw[(first + k) % n];
        let last = out.last().copied();
        let v = if wraps_v { last.map_or(v, |l| near(v, l[1])) } else { v };
        let Some(u) = u else {
            pole = Some(v);
            continue;
        };
        match (last, pole.take()) {
            (None, _) => out.push([u, v]),
            (Some(l), None) => out.push([near(u, l[0]), v]),
            (Some(l), Some(pv)) => {
                // material on the left: along the upper pole u falls, along the lower one it grows
                let up = (pv > l[1]) == same;
                let mut u = near(u, l[0]);
                if up && u >= l[0] - 1e-6 {
                    u -= TAU;
                } else if !up && u <= l[0] + 1e-6 {
                    u += TAU;
                }
                let m = ((u - l[0]).abs() / (PI / 90.0)).ceil().max(1.0);
                out.extend((0..=m as usize).map(|i| [l[0] + (u - l[0]) * i as f64 / m, pv]));
                out.push([u, v]);
            }
        }
    }
    let (p, q) = (out[0], out[out.len() - 1]);
    if (p[0] - q[0]).abs() > 1e-3 || (p[1] - q[1]).abs() > 1e-2 {
        return Err("a loop does not close on its surface (missing seam)".into());
    }
    out.pop();
    Ok(out)
}

impl File {
    /// Area and volume share of a face; its points go to `bb`, its edges to `used`.
    fn face(&self, id: usize, used: &mut HashMap<usize, [usize; 2]>, bb: &mut Check) -> Res<[f64; 2]> {
        let f = self.get(id, "ADVANCED_FACE")?;
        let same = yes(f.get(3))?;
        let (a, s) = self.surface(re(f.get(2))?)?;
        let mut sum = [0.0; 2];
        let mut outer = 0;
        for b in list(f.get(1))? {
            let kind = self.kind(b);
            outer += usize::from(kind == "FACE_OUTER_BOUND");
            let bound = self.get(b, kind)?;
            let mut pts: Vec<P> = Vec::new();
            for o in list(self.get(re(bound.get(1))?, "EDGE_LOOP")?.get(1))? {
                let oe = self.get(o, "ORIENTED_EDGE")?;
                let (e, fwd) = (re(oe.get(3))?, yes(oe.get(4))?);
                used.entry(e).or_default()[usize::from(fwd)] += 1;
                let mut p = self.edge(e)?;
                if !fwd {
                    p.reverse();
                }
                if pts.last().is_some_and(|l| len(sub(*l, p[0])) > 1e-6) {
                    return Err("its loop has a gap".into());
                }
                pts.pop();
                pts.extend(p);
            }
            let end = pts.pop().ok_or("it has an empty loop")?;
            if pts.is_empty() || len(sub(end, pts[0])) > 1e-6 {
                return Err("its loop is open".into());
            }
            for p in &pts {
                grow(bb, *p);
            }
            let uv = unroll(&s, &a, &pts, same)?;
            let mut part = [0.0; 2];
            for i in 0..uv.len() {
                let (p, q) = (uv[i], uv[(i + 1) % uv.len()]);
                let du = q[0] - p[0];
                if du == 0.0 {
                    continue;
                }
                // Simpson along the edge
                let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                for (w, c) in [(1.0, p), (4.0, mid), (1.0, q)] {
                    let g = s.over_v(&a, c[0], c[1]);
                    part = [part[0] - w * du / 6.0 * g[0], part[1] - w * du / 6.0 * g[1]];
                }
            }
            if !matches!(s, Surface::Plane) {
                let us = uv.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p[0]), m.1.max(p[0])));
                let vs = uv.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p[1]), m.1.max(p[1])));
                for i in 0..=48 {
                    for j in 0..=24 {
                        let (i, j) = (i as f64 / 48.0, j as f64 / 24.0);
                        grow(bb, s.at(&a, us.0 + (us.1 - us.0) * i, vs.0 + (vs.1 - vs.0) * j));
                    }
                }
            }
            // seen from outside the outer loop turns left, holes turn right
            let left = (part[0] > 0.0) == same;
            if left != (kind == "FACE_OUTER_BOUND") {
                return Err(format!("its {kind} runs the wrong way"));
            }
            sum = [sum[0] + part[0], sum[1] + part[1]];
        }
        if outer != 1 {
            return Err(format!("it has {outer} outer loops"));
        }
        let sign = if same { 1.0 } else { -1.0 };
        if sum[0] * sign <= 0.0 {
            return Err("its area is negative".into());
        }
        // the loop of a flipped face already runs the other way round, so its volume has the right sign
        Ok([sum[0] * sign, sum[1] / 3.0])
    }

    /// Volume of a shell; problems are noted.
    fn shell(&self, id: usize, closed: bool, c: &mut Check) -> Res<f64> {
        let faces = list(self.get(id, if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" })?.get(1))?;
        let mut used = HashMap::new();
        let mut vol = 0.0;
        for f in faces {
            match self.face(f, &mut used, c) {
                Ok(x) => vol += x[1],
                Err(e) => c.problems.push(format!("face #{f}: {e}")),
            }
            c.faces += 1;
            let s = self.get(f, "ADVANCED_FACE")?.get(2);
            c.round += usize::from(self.kind(re(s)?) != "PLANE");
        }
        let bad = used.values().filter(|n| if closed { **n != [1, 1] } else { n[0] > 1 || n[1] > 1 }).count();
        if bad > 0 {
            c.problems.push(format!("shell #{id}: {bad} edges are not shared by exactly two faces"));
        }
        Ok(vol)
    }
}

fn grow(c: &mut Check, p: P) {
    for k in 0..3 {
        c.min[k] = c.min[k].min(p[k]);
        c.max[k] = c.max[k].max(p[k]);
    }
}

fn refs(v: &[Val], out: &mut Vec<usize>) {
    for x in v {
        match x {
            Val::Ref(i) => out.push(*i),
            Val::List(l) | Val::Typed(_, l) => refs(l, out),
            _ => {}
        }
    }
}

/// Read a STEP file and check it.
pub fn check(b: &[u8]) -> Result<Check, String> {
    let f = File { e: parse(b)? };
    let mut c = Check { min: [f64::MAX; 3], max: [f64::MIN; 3], ..Default::default() };
    let mut ids: Vec<usize> = f.e.keys().copied().collect();
    ids.sort_unstable();
    let mut pointed = std::collections::HashSet::new();
    for id in &ids {
        for (_, v) in &f.e[id] {
            let mut r = Vec::new();
            refs(v, &mut r);
            for x in r {
                if !f.e.contains_key(&x) {
                    c.problems.push(format!("#{id} points to #{x}, which is missing"));
                }
                pointed.insert(x);
            }
        }
    }
    for id in &ids {
        let v = |n: &str| f.get(*id, n);
        match f.kind(*id) {
            "MANIFOLD_SOLID_BREP" => {
                c.solids += 1;
                let vol = f.shell(re(v("MANIFOLD_SOLID_BREP")?.get(1))?, true, &mut c)?;
                note(&mut c, *id, vol, true);
            }
            "BREP_WITH_VOIDS" => {
                c.solids += 1;
                let a = v("BREP_WITH_VOIDS")?;
                let vol = f.shell(re(a.get(1))?, true, &mut c)?;
                note(&mut c, *id, vol, true);
                for o in list(a.get(2))? {
                    let s = f.get(o, "ORIENTED_CLOSED_SHELL")?;
                    let sign = if yes(s.get(3))? { 1.0 } else { -1.0 };
                    let vol = f.shell(re(s.get(2))?, true, &mut c)? * sign;
                    note(&mut c, o, vol, false);
                }
            }
            "SHELL_BASED_SURFACE_MODEL" => {
                for s in list(v("SHELL_BASED_SURFACE_MODEL")?.get(1))? {
                    c.open += 1;
                    f.shell(s, false, &mut c)?;
                }
            }
            "NEXT_ASSEMBLY_USAGE_OCCURRENCE" => {
                if let Some(Val::Text(t)) = v("NEXT_ASSEMBLY_USAGE_OCCURRENCE")?.get(1) {
                    c.parts.push(t.clone());
                }
            }
            "STYLED_ITEM" => c.colors += 1,
            _ => {}
        }
    }
    if c.parts.is_empty() {
        for id in &ids {
            if let Some(Val::Text(t)) = f.get(*id, "PRODUCT").ok().and_then(|a| a.first()) {
                c.parts.push(t.clone());
            }
        }
    }
    if c.solids + c.open == 0 {
        return Err("no solids or surfaces in it".into());
    }
    Ok(c)
}

/// Add a shell's volume; it must have the right sign.
fn note(c: &mut Check, id: usize, vol: f64, solid: bool) {
    if (vol > 0.0) != solid {
        c.problems.push(format!("#{id} is inside out ({vol:.3} mm3)"));
    }
    c.volume += vol;
}

/// One line for `info file.step`.
pub fn info(p: &Path, b: &[u8]) -> Result<String, String> {
    let c = check(b)?;
    let n = |x: f64| {
        let s = format!("{x:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let mut s = format!(
        "{} parts={} solids={}{} faces={} round={} size={}x{}x{}mm volume={}cm3 bytes={}",
        p.file_name().and_then(|s| s.to_str()).unwrap_or("step"),
        c.parts.len(),
        c.solids,
        if c.open > 0 { format!(" open={}", c.open) } else { String::new() },
        c.faces,
        c.round,
        n(c.max[0] - c.min[0]),
        n(c.max[1] - c.min[1]),
        n(c.max[2] - c.min[2]),
        n(c.volume / 1000.0),
        b.len()
    );
    for e in c.problems.iter().take(8) {
        s += &format!("\n  problem: {e}");
    }
    if c.problems.len() > 8 {
        s += &format!("\n  ... and {} more", c.problems.len() - 8);
    }
    Ok(s)
}
