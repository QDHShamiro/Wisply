//! Reading STL, 3MF and GLB of other programs: round trips through our own writers, hand-made
//! files with what slicers and CAD programs really write, and broken files that must give an
//! error instead of a crash or a full memory.
use std::fmt::Write;
use std::path::{Path, PathBuf};
use wisply_forge::export::zip::{self, Zip};
use wisply_forge::export::{glb, stl, threemf};
use wisply_forge::import::{self, ImpFile, open_edges, read_3mf, read_glb, read_stl, wholes};
use wisply_forge::math::{V3, v3};
use wisply_forge::mesh::Raw;
use wisply_forge::pipeline::{self, Model};

/// Not the same from any side, so a swapped or mirrored axis shows.
const TOY: &str = "model toy\npart body mat=red\n  box 0.1 0.06 0.08 at 0 0.03 0\npart knob mat=blue\n  \
                   sphere 0.012 at 0.03 0.072 0.02\n  box 0.01 0.02 0.03 at -0.03 0.07 -0.02\n";

fn toy() -> Model {
    let (m, diags) = pipeline::build_model("toy.forge", TOY);
    assert!(diags.iter().all(|d| !d.is_error()), "{:?}", diags.iter().map(|d| &d.msg).collect::<Vec<_>>());
    m.unwrap()
}

fn node_raw(m: &Model, i: usize) -> Raw {
    let mut r = Raw::default();
    for p in &m.nodes[i].prims {
        let pos = p.mesh.pos.iter().map(|q| *q + m.nodes[i].pos).collect();
        r.append(&Raw { pos, tri: p.mesh.idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect() });
    }
    r
}

fn all(f: &ImpFile) -> Raw {
    let mut r = Raw::default();
    f.meshes.iter().for_each(|m| r.append(&m.raw));
    r
}

#[track_caller]
fn near(a: V3, b: V3, tol: f32) {
    assert!((a - b).len() <= tol, "{a:?} is not {b:?}");
}

#[track_caller]
fn same(got: &Raw, want: &Raw) {
    assert_eq!(got.tri.len(), want.tri.len(), "triangles");
    near(got.bounds().min, want.bounds().min, 2e-6);
    near(got.bounds().max, want.bounds().max, 2e-6);
    let (a, b) = (got.volume(), want.volume());
    assert!(b > 0.0 && (a - b).abs() < 1e-3 * b, "volume {a} is not {b}");
    assert_eq!(open_edges(&import::clean(got).0), 0, "open edges");
}

fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("forge_import").join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ------------------------------------------------------------------------------- hand-made files

/// A box from `at`, `size` big, Z-up, outward triangles. The last two are the top.
fn cube(at: [f32; 3], size: f32) -> ([[f32; 3]; 8], [[u32; 3]; 12]) {
    let p = std::array::from_fn(|i| std::array::from_fn(|k| at[k] + if i >> k & 1 == 1 { size } else { 0.0 }));
    let t = [
        [0, 2, 3],
        [0, 3, 1],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
        [4, 5, 7],
        [4, 7, 6],
    ];
    (p, t)
}

/// `<mesh>` of a cube; `top` are the attributes of its two upper triangles.
fn cube_xml(size: f32, top: &str) -> String {
    let (p, t) = cube([0.0; 3], size);
    let mut x = "<mesh><vertices>".to_string();
    p.iter().for_each(|[a, b, c]| write!(x, "<vertex x=\"{a}\" y=\"{b}\" z=\"{c}\"/>").unwrap());
    x += "</vertices><triangles>";
    for (i, [a, b, c]) in t.iter().enumerate() {
        write!(x, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\" {}/>", if i > 9 { top } else { "" }).unwrap();
    }
    x + "</triangles></mesh>"
}

fn model_xml(attrs: &str, resources: &str, build: &str) -> String {
    format!("<?xml version=\"1.0\"?>\n<model {attrs}><resources>{resources}</resources><build>{build}</build></model>")
}

const MAIN: &str = "3D/3dmodel.model";

/// A package with only a main model.
fn pack(attrs: &str, resources: &str, build: &str) -> Vec<u8> {
    zip::write(&[(MAIN, model_xml(attrs, resources, build).as_bytes())])
}

fn stl_bin(head: &str, tris: &[[[f32; 3]; 3]]) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[..head.len()].copy_from_slice(head.as_bytes());
    b.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        b.extend([0u8; 12]);
        t.iter().flatten().for_each(|x| b.extend(x.to_le_bytes()));
        b.extend([0u8; 2]);
    }
    b
}

fn cube_tris(at: [f32; 3], size: f32) -> Vec<[[f32; 3]; 3]> {
    let (p, t) = cube(at, size);
    t.iter().map(|t| t.map(|i| p[i as usize])).collect()
}

fn stl_text(name: &str, at: [f32; 3], size: f32) -> String {
    let mut s = format!("solid {name}\n");
    for t in cube_tris(at, size) {
        s += "  facet normal 0 0 0\n    outer loop\n";
        t.iter().for_each(|[x, y, z]| writeln!(s, "      vertex {x:e} {y} {z}").unwrap());
        s += "    endloop\n  endfacet\n";
    }
    s + "endsolid\n"
}

fn glb_of(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut j = json.as_bytes().to_vec();
    j.resize(j.len().next_multiple_of(4), b' ');
    let mut b = b"glTF".to_vec();
    b.extend(2u32.to_le_bytes());
    b.extend(((28 + j.len() + bin.len()) as u32).to_le_bytes());
    b.extend((j.len() as u32).to_le_bytes());
    b.extend(b"JSON");
    b.extend(&j);
    b.extend((bin.len() as u32).to_le_bytes());
    b.extend(b"BIN\0");
    b.extend(bin);
    b
}

// ------------------------------------------------------------------------------------ good files

#[test]
fn stl_keeps_triangles_size_and_place() {
    let m = toy();
    let f = read_stl(&stl::write(&m)).unwrap();
    let mut want = node_raw(&m, 0);
    want.append(&node_raw(&m, 1));
    same(&all(&f), &want);
    assert_eq!((f.meshes.len(), f.unit), (1, Some(0.001)));
    // STL repeats every corner, the reader does not
    assert!(f.meshes[0].raw.pos.len() < want.tri.len(), "{} points", f.meshes[0].raw.pos.len());
}

#[test]
fn stl_text_and_odd_binaries() {
    let two = stl_text("lower part", [0.0; 3], 20.0) + &stl_text("upper", [0.0, 0.0, 20.0], 10.0);
    for s in [two.clone(), two.to_uppercase(), two.replace('\n', "\r\n"), format!("\u{feff}\n{two}")] {
        let f = read_stl(s.as_bytes()).unwrap();
        let names: Vec<_> = f.meshes.iter().map(|m| m.name.to_lowercase()).collect();
        assert_eq!(names, ["lower part", "upper"]);
        let r = &f.meshes[1].raw;
        assert_eq!((r.pos.len(), r.tri.len(), open_edges(r)), (8, 12, 0));
        near(r.bounds().min, v3(0.0, 0.02, -0.01), 1e-6);
        near(r.bounds().max, v3(0.01, 0.03, 0.0), 1e-6);
        assert!((r.volume() - 1e-6).abs() < 1e-9);
    }
    // binary files that call themselves "solid", some with bytes after the end
    let mut b = stl_bin("solid made by a CAD program", &cube_tris([1.0, 2.0, 3.0], 10.0));
    for _ in 0..2 {
        let f = read_stl(&b).unwrap();
        assert_eq!(f.meshes[0].raw.tri.len(), 12);
        near(f.meshes[0].raw.bounds().min, v3(0.001, 0.003, -0.012), 1e-6);
        b.extend([0; 7]);
    }
}

#[test]
fn threemf_keeps_parts_names_and_colours() {
    let m = toy();
    let f = read_3mf(&threemf::write(&m)).unwrap();
    let parts = wholes(&f);
    assert_eq!(parts.len(), m.nodes.len());
    for (i, w) in parts.iter().enumerate() {
        assert_eq!(w.name, m.nodes[i].name);
        same(&w.raw, &node_raw(&m, i));
        let mat = &m.mats[m.nodes[i].prims[0].mat];
        let k = w.mats[0].unwrap();
        assert_eq!(f.mats[k], mat.key);
        let want = threemf::srgb_of(mat);
        assert!((0..3).all(|c| (f.colors[k][c] - want[c]).abs() < 0.003), "{:?} is not {want:?}", f.colors[k]);
    }
    assert_eq!((f.unit, f.no_mat), (None, 0));
}

#[test]
fn threemf_places_parts_like_a_slicer() {
    // a pair of cubes, one moved, one mirrored, the whole pair lifted; inches; a support block
    let res = format!(
        "<object id=\"1\" name=\"A &amp; B &#x41;\" type=\"model\">{}</object>\
         <object id=\"2\" type=\"support\">{}</object><!-- <object id=\"9\"> -->\
         <object id=\"3\" name='pair'><components><component objectid=\"1\" transform=\"1 0 0 0 1 0 0 0 1 2 0 0\"/>\
         <component objectid=\"1\" transform=\"-1 0 0 0 1 0 0 0 1 0 0 0\"/><component objectid=\"2\"/></components></object>",
        cube_xml(1.0, ""),
        cube_xml(9.0, "")
    );
    let item = "<item objectid=\"3\" transform=\"1 0 0 0 1 0 0 0 1 0 0 4\"/>";
    let f = read_3mf(&pack("unit=\"inch\"", &res, item)).unwrap();
    let parts = wholes(&f);
    assert_eq!(parts.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["A & B A"; 2]);
    let i = 0.0254;
    near(parts[0].raw.bounds().min, v3(2.0 * i, 4.0 * i, -i), 1e-6);
    near(parts[0].raw.bounds().max, v3(3.0 * i, 5.0 * i, 0.0), 1e-6);
    near(parts[1].raw.bounds().min, v3(-i, 4.0 * i, -i), 1e-6);
    // the mirrored one is not inside out
    for w in &parts {
        assert!((w.raw.volume() - i * i * i).abs() < 1e-8, "{}", w.raw.volume());
    }

    // the object in its own file, with a prefix, as Bambu and Prusa write it; found through .rels
    let sub = model_xml("unit=\"millimeter\"", &format!("<object id=\"7\">{}</object>", cube_xml(10.0, "")), "");
    let main = model_xml(
        "unit=\"millimeter\" xmlns:p=\"http://schemas.microsoft.com/3dmanufacturing/production/2015/06\"",
        "<object id=\"1\" name=\"plate\"><components><component p:path=\"/3D/Objects/a.model\" objectid=\"7\"/></components></object>",
        "<item objectid=\"1\"/>",
    )
    .replace("<resources>", "<m:resources>")
    .replace("</resources>", "</m:resources>");
    let rels = "<Relationships><Relationship Target=\"/3D/Other.model\" Id=\"r\" \
                Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
    let b = zip::write(&[
        ("_rels/.rels", rels.as_bytes()),
        ("3D/other.model", main.as_bytes()),
        ("3D/Objects/A.model", sub.as_bytes()),
    ]);
    let f = read_3mf(&b).unwrap();
    assert_eq!((f.meshes.len(), f.meshes[0].name.as_str()), (1, "plate"));
    assert!((f.meshes[0].raw.volume() - 1e-6).abs() < 1e-9);
}

#[test]
fn two_colours_are_one_closed_thing() {
    let res = format!(
        "<basematerials id=\"5\"><base name=\"white\" displaycolor=\"#FFFFFF\"/><base name=\"top\" displaycolor=\"#FF8000FF\"/>\
         </basematerials><object id=\"1\" name=\"die\" pid=\"5\" pindex=\"0\">{}</object>",
        cube_xml(30.0, "pid=\"5\" p1=\"1\"")
    );
    let f = read_3mf(&pack("", &res, "<item objectid=\"1\"/>")).unwrap();
    assert_eq!(f.meshes.iter().map(|m| m.raw.tri.len()).collect::<Vec<_>>(), [10, 2]);
    assert_eq!(f.mats, ["white", "top"]);
    let found = import::doctor(&f);
    assert!(found.iter().all(|x| !matches!(x.code, "open" | "scale" | "material")), "{found:?}");

    let (m, _) = import::fix(&f);
    assert_eq!((m.nodes.len(), m.nodes[0].prims.len(), m.tri_count()), (1, 2, 12));
    assert!(m.nodes[0].closed);
    let top = &m.nodes[0].prims[1];
    assert_eq!((m.mats[top.mat].key.as_str(), top.mesh.tri_count()), ("top", 2));
    let c = threemf::srgb_of(&m.mats[top.mat]);
    assert!((c[0] - 1.0).abs() < 0.01 && (c[1] - 0.502).abs() < 0.01 && c[2] < 0.01, "{c:?}");
    assert!(top.mesh.nrm.iter().all(|n| n.y > 0.99), "the top looks up");
}

#[test]
fn zip_of_other_programs() {
    // stored, with zip64 numbers everywhere and a comment at the end, like lib3mf writes them
    let xml = model_xml("", &format!("<object id=\"1\">{}</object>", cube_xml(10.0, "")), "<item objectid=\"1\"/>");
    let b = stored(MAIN, xml.as_bytes(), xml.len() as u64, 0, true);
    assert_eq!(read_3mf(&b).unwrap().meshes[0].raw.tri.len(), 12);
    let z = Zip::open(&b).unwrap();
    assert_eq!(z.get("3d/3DMODEL.model").unwrap().unwrap(), xml.as_bytes());
    assert!(z.get("nothing").unwrap().is_none());
}

/// A zip with one stored entry; `size` is what it claims to unpack to.
fn stored(name: &str, data: &[u8], size: u64, flags: u16, zip64: bool) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(data);
    let mut b = Vec::new();
    b.extend(0x0403_4b50u32.to_le_bytes());
    b.extend([45, 0, flags as u8, 0, 0, 0, 0, 0, 0, 0]);
    b.extend(crc.sum().to_le_bytes());
    b.extend((data.len() as u32).to_le_bytes());
    b.extend((size as u32).to_le_bytes());
    b.extend((name.len() as u16).to_le_bytes());
    b.extend([0, 0]);
    b.extend(name.as_bytes());
    b.extend(data);
    let dir = b.len() as u64;
    let short = |v: u64| if zip64 { u32::MAX } else { v as u32 }.to_le_bytes();
    b.extend(0x0201_4b50u32.to_le_bytes());
    b.extend([45, 0, 45, 0, flags as u8, 0, 0, 0, 0, 0, 0, 0]);
    b.extend(crc.sum().to_le_bytes());
    b.extend(short(data.len() as u64));
    b.extend(short(size));
    b.extend((name.len() as u16).to_le_bytes());
    b.extend([if zip64 { 28 } else { 0 }, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    b.extend(short(0));
    b.extend(name.as_bytes());
    if zip64 {
        b.extend([1, 0, 24, 0]);
        [size, data.len() as u64, 0].iter().for_each(|v| b.extend(v.to_le_bytes()));
    }
    let end = b.len() as u64;
    if zip64 {
        b.extend(0x0606_4b50u32.to_le_bytes());
        b.extend(44u64.to_le_bytes());
        b.extend([45, 0, 45, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        [1, 1, end - dir, dir].iter().for_each(|v| b.extend(v.to_le_bytes()));
        b.extend(0x0706_4b50u32.to_le_bytes());
        b.extend([0; 4]);
        b.extend(end.to_le_bytes());
        b.extend(1u32.to_le_bytes());
    }
    b.extend(0x0605_4b50u32.to_le_bytes());
    b.extend([0; 4]);
    let n = if zip64 { u16::MAX } else { 1 }.to_le_bytes();
    b.extend([n, n].concat());
    b.extend(short(end - dir));
    b.extend(short(dir));
    let note = b"a comment";
    b.extend((note.len() as u16).to_le_bytes());
    b.extend(note);
    b
}

#[test]
fn meshes_in_a_model_and_their_unit() {
    let d = tmp("unit");
    std::fs::write(d.join("cube.stl"), stl_bin("", &cube_tris([5.0; 3], 20.0))).unwrap();
    let res = format!("<object id=\"1\" name=\"c\">{}</object>", cube_xml(20.0, ""));
    std::fs::write(d.join("cube.3mf"), pack("unit=\"centimeter\"", &res, "<item objectid=\"1\"/>")).unwrap();
    let run = |line: &str| {
        let src = format!("model t\npart a mat=red\n  mesh {line}\n");
        let (m, diags) = pipeline::build_model(d.join("t.forge").to_str().unwrap(), &src);
        let said = diags.iter().filter(|x| x.is_error() || x.to_string().contains("warn")).map(|x| x.to_string());
        (m.map_or(0.0, |m| m.bounds.size().max_elem()), said.collect::<Vec<_>>())
    };
    for (line, size, says) in [
        ("\"cube.stl\"", 0.02, "read as mm: 0.02x0.02x0.02 m"),
        ("\"cube.stl\" unit=mm", 0.02, ""),
        ("\"cube.stl\" unit=cm", 0.2, ""),
        ("\"cube.stl\" unit=in", 0.508, ""),
        ("\"cube.stl\" fit=0.5", 0.5, ""),
        ("\"cube.3mf\"", 0.2, ""),
        ("\"cube.3mf\" unit=mm", 0.2, "knows its own unit"),
        ("\"cube.stl\" unit=elle", 0.0, "unit=mm|cm|m|in|ft"),
        ("\"none.stl\"", 0.0, "cannot read"),
        ("\"cube.3mf\" pick=x", 0.0, "meshes in the file: c"),
    ] {
        let (got, said) = run(line);
        assert!((got - size).abs() < 1e-3 * size.max(1e-3), "{line}: {got} m, {said:?}");
        assert_eq!(said.is_empty(), says.is_empty(), "{line}: {said:?}");
        assert!(said.iter().any(|x| x.contains(says)) || says.is_empty(), "{line}: {said:?}");
    }
}

#[test]
fn doctor_turns_a_small_print_into_a_clean_glb() {
    let d = tmp("doctor");
    // a 15 mm cube without its last triangle
    let (p, out) = (d.join("ring.stl"), d.join("ring.glb"));
    std::fs::write(&p, stl_bin("", &cube_tris([0.0; 3], 15.0)[..11])).unwrap();
    let said = pipeline::info(&p).unwrap();
    assert!(said.contains("tris=11") && said.contains("size=0.015x0.015x0.015 (no unit"), "{said}");
    let (said, clean) = import::doctor_cmd(&p, Some(&out)).unwrap();
    assert!(clean && said.contains("closed 1 holes") && !said.contains("scaled by"), "{said}");
    let r = all(&import::read_file(&out).unwrap());
    assert_eq!(r.tri.len(), 12);
    near(r.bounds().size(), v3(0.015, 0.015, 0.015), 1e-6);
}

// ---------------------------------------------------------------------------------- broken files

#[track_caller]
fn refused(what: &str, r: Result<ImpFile, String>, says: &str) {
    let e = r.err().unwrap_or_else(|| panic!("{what}: was read"));
    assert!(e.contains(says), "{what}: {e}");
    assert!(e.len() < 200, "{what}: {} characters", e.len());
}

#[test]
fn broken_stl_gives_an_error() {
    let good = stl_bin("", &cube_tris([0.0; 3], 1.0));
    let mut many = good.clone();
    many[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    let text = stl_text("a", [0.0; 3], 1.0);
    refused("empty", read_stl(b""), "too short");
    refused("only a name", read_stl(b"solid x"), "too short");
    refused("no triangles", read_stl(b"solid x\nendsolid x\n"), "no triangles");
    refused("cut off", read_stl(&good[..good.len() - 1]), "12 triangles announced, 11 there");
    refused("huge count", read_stl(&many), "announced");
    refused("bad number", read_stl(text.replacen("vertex", "vertex x", 1).as_bytes()), "line 4");
    refused("cut off text", read_stl(&text.as_bytes()[..text.rfind("endloop").unwrap()]), "not finished");

    // numbers that are none are dropped with their triangle
    let mut t = cube_tris([0.0; 3], 1.0);
    t[3][1][2] = f32::NAN;
    t[4][0][0] = f32::INFINITY;
    let f = read_stl(&stl_bin("", &t)).unwrap();
    assert!(import::doctor(&f).iter().any(|x| x.code == "nan"));
    assert!(import::fix(&f).0.nodes[0].prims[0].mesh.pos.iter().all(|p| p.len() < 10.0));
}

#[test]
fn broken_3mf_gives_an_error() {
    let object = |id: u32, inner: &str| format!("<object id=\"{id}\">{inner}</object>");
    let uses = |ids: &[u32]| {
        let c: String = ids.iter().map(|i| format!("<component objectid=\"{i}\"/>")).collect();
        format!("<components>{c}</components>")
    };
    let item = "<item objectid=\"1\"/>";
    let one = |inner: &str| read_3mf(&pack("", &object(1, inner), item));
    let good = pack("", &object(1, &cube_xml(1.0, "")), item);
    assert!(read_3mf(&good).is_ok());

    refused("no zip", read_3mf(b"hello"), "not a zip");
    refused("cut off", read_3mf(&good[..good.len() / 2]), "not a zip file, or cut off");
    refused("no model", read_3mf(&zip::write(&[("a.txt", b"x")])), "3d/3dmodel.model is missing");
    let mut flipped = good.clone();
    flipped[60] ^= 0x55;
    assert!(read_3mf(&flipped).is_err(), "a changed byte is found");
    refused("locked", read_3mf(&stored(MAIN, b"x", 1, 1, false)), "encrypted");
    refused("bomb", read_3mf(&stored(MAIN, b"x", 3 << 30, 0, false)), "unpacks to more than 512 MB");
    refused("wrong size", read_3mf(&stored(MAIN, b"xy", 1, 0, false)), "bad size or crc");
    let mut far = stored(MAIN, b"x", 1, 0, false);
    let dir = far.len() - 9 - 6;
    far[dir..dir + 4].copy_from_slice(&0xffff_fff0u32.to_le_bytes());
    refused("directory outside", read_3mf(&far), "cut off zip");

    refused("nothing in it", read_3mf(&pack("", "", "")), "no triangles");
    refused("unit", read_3mf(&pack("unit=\"parsec\"", "", "")), "unknown unit");
    refused("missing object", read_3mf(&pack("", "", item)), "object 1 is missing");
    refused("bad id", read_3mf(&pack("", "", "<item objectid=\"-1\"/>")), "bad objectid");
    refused("no id", read_3mf(&pack("", "", "<item/>")), "without objectid");
    refused("bad number", one(&cube_xml(1.0, "").replacen("x=\"1\"", "x=\"1e999\"", 1)), "bad vertex");
    refused("no z", one(&cube_xml(1.0, "").replacen("z=\"0\"", "", 1)), "bad vertex");
    refused("missing corner", one(&cube_xml(1.0, "").replacen("v2=\"2\"", "v2=\"8\"", 1)), "missing vertex");
    refused("matrix", read_3mf(&pack("", "", "<item objectid=\"1\" transform=\"1 0 0\"/>")), "12 numbers");
    refused("cut off tag", read_3mf(&zip::write(&[(MAIN, b"<model><object id=\"1")])), "cut off XML");
    refused("cut off object", read_3mf(&zip::write(&[(MAIN, b"<model><object id=\"1\"><mesh>")])), "cut off XML");
    let bomb = b"<!DOCTYPE m [<!ENTITY a \"aaaa\"><!ENTITY b \"&a;&a;\">]><model/>";
    refused("entities", read_3mf(&zip::write(&[(MAIN, bomb)])), "document type");

    refused("in itself", one(&uses(&[1])), "part of itself");
    let ring = object(1, &uses(&[2])) + &object(2, &uses(&[1]));
    refused("ring", read_3mf(&pack("", &ring, item)), "part of itself");
    let chain = |n: u32, w: usize, last: &str| {
        let mut s: String = (1..n).map(|i| object(i, &uses(&vec![i + 1; w]))).collect();
        s += &object(n, last);
        read_3mf(&pack("", &s, item))
    };
    refused("deep", chain(60, 1, &cube_xml(1.0, "")), "too deep");
    refused("doubling", chain(30, 2, &cube_xml(1.0, "")), "more than 100000");
    let points = "<vertex x=\"0\" y=\"0\" z=\"0\"/>".repeat(60_000);
    let points = format!("<mesh><vertices>{points}</vertices></mesh>");
    refused("many points", chain(5, 10, &points), "triangles");
}

#[test]
fn broken_glb_gives_an_error() {
    let acc = |a: &str| {
        let j = format!(
            "{{\"nodes\":[{{\"mesh\":0}}],\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}}}}]}}],\
             \"bufferViews\":[{{\"byteLength\":36,\"byteOffset\":0}}],\"accessors\":[{a}]}}"
        );
        glb_of(&j, &[0; 36])
    };
    let vec3 = |rest: &str| acc(&format!("{{\"type\":\"VEC3\",\"componentType\":5126,{rest}}}"));
    assert_eq!(read_glb(&vec3("\"bufferView\":0,\"count\":3")).unwrap().meshes[0].raw.pos.len(), 3);
    refused("no glb", read_glb(b"glTF"), "truncated");
    refused("outside", read_glb(&vec3("\"bufferView\":0,\"count\":4")), "outside the buffer");
    refused("offset", read_glb(&vec3("\"bufferView\":0,\"count\":1,\"byteOffset\":1e300")), "outside the buffer");
    refused("huge", read_glb(&vec3("\"bufferView\":0,\"count\":1e18")), "too big");
    refused("no data", read_glb(&vec3("\"count\":50000000")), "without data");
    refused("no view", read_glb(&vec3("\"bufferView\":7,\"count\":3")), "bad bufferView");
    refused("no accessor", read_glb(&acc("")), "bad accessor");
    assert!(glb::read(&acc("")).is_err());
    assert!(glb::read(&vec3("\"bufferView\":7,\"count\":3")).is_err());

    let deep = format!("{{\"a\":{}", "[".repeat(200_000));
    refused("deep json", read_glb(&glb_of(&deep, &[])), "too deep");

    let ring = glb_of("{\"nodes\":[{\"children\":[1]},{\"children\":[0]}],\"scenes\":[{\"nodes\":[0]}]}", &[]);
    refused("ring", read_glb(&ring), "too deep");
    assert!(glb::read(&ring).is_err());
    let missing = glb_of("{\"nodes\":[{\"children\":[9]},{\"mesh\":9}],\"accessors\":[],\"meshes\":[]}", &[]);
    assert!(glb::read(&missing).is_err());
    // every node twice in the one above: 2^50 nodes from 50
    let nodes: Vec<_> = (1..=50).map(|i| format!("{{\"children\":[{i},{i}]}}")).collect();
    let twice = format!("{{\"nodes\":[{},{{}}],\"scenes\":[{{\"nodes\":[0]}}]}}", nodes.join(","));
    refused("doubling", read_glb(&glb_of(&twice, &[])), "nodes");
}

/// Every file cut at any place and with any byte changed: an error or a mesh, never a crash.
#[test]
fn damaged_files_never_crash() {
    let xml = model_xml(
        "",
        &format!("<object id=\"1\" name=\"&lt;x\">{}</object>", cube_xml(1.0, "")),
        "<item objectid=\"1\"/>",
    );
    let m = toy();
    let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
    let glb_file = glb::write(&m, &none);
    // the structure is at the start (JSON) or at the end (zip directory)
    let files: [(&str, Vec<u8>, usize); 4] = [
        ("stl", stl_bin("", &cube_tris([0.0; 3], 1.0)), 700),
        ("text", stl_text("a", [0.0; 3], 1.0).into_bytes(), 700),
        ("3mf", stored(MAIN, xml.as_bytes(), xml.len() as u64, 0, true), 4000),
        ("glb", glb_file, 3000),
    ];
    let read = |kind: &str, b: &[u8]| {
        let f = match kind {
            "stl" | "text" => read_stl(b),
            "3mf" => read_3mf(b),
            _ => {
                let _ = glb::read(b);
                read_glb(b)
            }
        };
        if let Ok(f) = f {
            import::doctor(&f);
        }
    };
    for (kind, good, n) in &files {
        for i in (0..good.len().min(*n)).step_by(3) {
            read(kind, &good[..i]);
            let mut b = good.clone();
            for v in [0, 0xff, b[i].wrapping_add(1)] {
                b[i] = v;
                read(kind, &b);
            }
        }
    }
    // the same on the text inside the package, past the checksum
    for i in (0..xml.len()).step_by(2).filter(|i| xml.is_char_boundary(*i)) {
        read("3mf", &zip::write(&[(MAIN, &xml.as_bytes()[..i])]));
        for v in *b"<\"0/9 " {
            let mut b = xml.clone().into_bytes();
            b[i] = v;
            read("3mf", &zip::write(&[(MAIN, &b)]));
        }
    }
}
