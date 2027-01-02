//! Builds people save and share: Sponge `.schem`, Litematica `.litematic`
//! and the game's own `.nbt`.

use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};

pub struct Build {
    pub size: [i32; 3],
    /// Runs along x, then z, then y.
    pub cells: Vec<u32>,
    pub palette: Vec<String>,
}

const MOST: i64 = 60_000_000;

#[derive(Debug, Clone)]
enum Tag {
    Num(i64),
    Float,
    Text(String),
    Bytes(Vec<u8>),
    Ints(Vec<i64>),
    List(Vec<Tag>),
    Map(Vec<(String, Tag)>),
}

impl Tag {
    fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn num(&self) -> Option<i64> {
        if let Tag::Num(n) = self { Some(*n) } else { None }
    }

    fn list(&self) -> &[Tag] {
        if let Tag::List(l) = self { l } else { &[] }
    }

    fn name(&self) -> String {
        let text = |t: Option<&Tag>| if let Some(Tag::Text(s)) = t { s.clone() } else { "air".into() };
        let mut out = text(self.get("Name"));
        if let Some(Tag::Map(p)) = self.get("Properties") {
            let p: Vec<String> = p.iter().map(|(k, v)| format!("{k}={}", text(Some(v)))).collect();
            out += &format!("[{}]", p.join(","));
        }
        out
    }
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if n > self.0.len() {
            bail!("the file is cut off");
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }

    fn int(&mut self, n: usize) -> Result<i64> {
        let b = self.take(n)?;
        let first = if b[0] > 127 { -1 } else { 0 };
        Ok(b.iter().fold(first, |v, x| v << 8 | *x as i64))
    }

    fn text(&mut self) -> Result<String> {
        let n = self.int(2)? as u16 as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    fn count(&mut self) -> Result<usize> {
        let n = self.int(4)?;
        if !(0..=MOST).contains(&n) {
            bail!("the build is too large");
        }
        Ok(n as usize)
    }

    fn tag(&mut self, kind: u8, deep: usize) -> Result<Tag> {
        if deep > 64 {
            bail!("the file is nested too deep");
        }
        Ok(match kind {
            1 => Tag::Num(self.int(1)?),
            2 => Tag::Num(self.int(2)?),
            3 => Tag::Num(self.int(4)?),
            4 => Tag::Num(self.int(8)?),
            5 => self.take(4).map(|_| Tag::Float)?,
            6 => self.take(8).map(|_| Tag::Float)?,
            7 => {
                let n = self.count()?;
                Tag::Bytes(self.take(n)?.to_vec())
            }
            8 => Tag::Text(self.text()?),
            9 => {
                let kind = self.int(1)? as u8;
                let n = self.count()?;
                if kind == 0 {
                    return Ok(Tag::List(Vec::new()));
                }
                Tag::List((0..n).map(|_| self.tag(kind, deep + 1)).collect::<Result<_>>()?)
            }
            10 => {
                let mut m = Vec::new();
                loop {
                    let kind = self.int(1)? as u8;
                    if kind == 0 {
                        break;
                    }
                    let key = self.text()?;
                    m.push((key, self.tag(kind, deep + 1)?));
                }
                Tag::Map(m)
            }
            11 | 12 => {
                let n = self.count()?;
                let wide = if kind == 11 { 4 } else { 8 };
                Tag::Ints((0..n).map(|_| self.int(wide)).collect::<Result<_>>()?)
            }
            _ => bail!("not a build"),
        })
    }
}

pub fn build(file: &Path) -> Result<Build> {
    let raw = std::fs::read(file)?;
    let mut data = Vec::new();
    if raw.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(&raw[..]).take(1 << 30).read_to_end(&mut data)?;
    } else {
        data = raw;
    }
    let mut r = Reader(&data);
    if r.int(1)? != 10 {
        bail!("not a build");
    }
    r.text()?;
    let root = r.tag(10, 0)?;
    let inner = root.get("Schematic").unwrap_or(&root);
    let b = if let Some(regions) = root.get("Regions") {
        litematic(regions)
    } else if root.get("blocks").is_some() {
        structure(&root)
    } else {
        sponge(inner)
    }?;
    if b.cells.len() as i64 != b.size.iter().map(|v| *v as i64).product::<i64>() {
        bail!("the build is not complete");
    }
    Ok(b)
}

fn sized(v: [i64; 3]) -> Result<[i32; 3]> {
    if v.iter().any(|n| *n < 1 || *n > 4096) || v.iter().product::<i64>() > MOST {
        bail!("a build of {}x{}x{} is too large", v[0], v[1], v[2]);
    }
    Ok(v.map(|n| n as i32))
}

fn sponge(t: &Tag) -> Result<Build> {
    let n = |k: &str| t.get(k).and_then(Tag::num).map(|v| v as u16 as i64).context("no size in the build");
    let size = sized([n("Width")?, n("Height")?, n("Length")?])?;
    let blocks = t.get("Blocks").unwrap_or(t);
    let Some(Tag::Map(names)) = blocks.get("Palette") else { bail!("an old .schematic file: save it again as .schem") };
    let mut palette = vec!["air".to_string(); names.len()];
    for (k, v) in names {
        if let Some(p) = v.num().and_then(|i| palette.get_mut(i as usize)) {
            *p = k.clone();
        }
    }
    let Some(Tag::Bytes(data)) = blocks.get("Data").or(blocks.get("BlockData")) else { bail!("no blocks in it") };
    let mut cells = Vec::new();
    let (mut v, mut at) = (0u32, 0);
    for b in data {
        v |= (*b as u32 & 127) << at;
        at += 7;
        if b & 128 == 0 {
            cells.push(v);
            (v, at) = (0, 0);
        } else if at > 28 {
            bail!("the build is damaged");
        }
    }
    Ok(Build { size, cells, palette })
}

fn structure(t: &Tag) -> Result<Build> {
    let three = |t: Option<&Tag>| -> [i64; 3] {
        let l = t.map(Tag::list).unwrap_or(&[]);
        [0, 1, 2].map(|i| l.get(i).and_then(Tag::num).unwrap_or(0))
    };
    let size = sized(three(t.get("size")))?;
    let mut palette: Vec<String> = t.get("palette").map(Tag::list).unwrap_or(&[]).iter().map(Tag::name).collect();
    palette.push("air".into());
    let mut cells = vec![palette.len() as u32 - 1; size.iter().map(|v| *v as usize).product()];
    for b in t.get("blocks").map(Tag::list).unwrap_or(&[]) {
        let [x, y, z] = three(b.get("pos"));
        let i = (y * size[2] as i64 + z) * size[0] as i64 + x;
        if let (Some(c), Some(s)) = (cells.get_mut(i as usize), b.get("state").and_then(Tag::num)) {
            *c = s as u32;
        }
    }
    Ok(Build { size, cells, palette })
}

fn litematic(regions: &Tag) -> Result<Build> {
    let Tag::Map(all) = regions else { bail!("no region in the litematic") };
    let volume = |t: &Tag| -> i64 {
        let s = |k: &str| t.get("Size").and_then(|s| s.get(k)).and_then(Tag::num).unwrap_or(0).abs();
        s("x") * s("y") * s("z")
    };
    let (_, t) = all.iter().max_by_key(|(_, t)| volume(t)).context("no region in the litematic")?;
    let n = |k: &str| t.get("Size").and_then(|s| s.get(k)).and_then(Tag::num).unwrap_or(0).abs();
    let size = sized([n("x"), n("y"), n("z")])?;
    let palette: Vec<String> = t.get("BlockStatePalette").map(Tag::list).unwrap_or(&[]).iter().map(Tag::name).collect();
    let Some(Tag::Ints(data)) = t.get("BlockStates") else { bail!("no blocks in it") };
    let bits = (usize::BITS - palette.len().saturating_sub(1).leading_zeros()).max(2) as usize;
    let count: usize = size.iter().map(|v| *v as usize).product();
    let word = |i: usize| data.get(i).copied().unwrap_or(0) as u64;
    let cells = (0..count)
        .map(|i| {
            let (w, at) = (i * bits / 64, i * bits % 64);
            let mut v = word(w) >> at;
            if at + bits > 64 {
                v |= word(w + 1) << (64 - at);
            }
            (v & ((1 << bits) - 1)) as u32
        })
        .collect();
    Ok(Build { size, cells, palette })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend((s.len() as u16).to_be_bytes());
        out.extend(s.as_bytes());
    }

    #[test]
    fn a_small_schem() {
        let mut d = vec![10];
        text(&mut d, "Schematic");
        for (k, v) in [("Width", 2u16), ("Height", 1), ("Length", 1)] {
            d.push(2);
            text(&mut d, k);
            d.extend(v.to_be_bytes());
        }
        d.push(10);
        text(&mut d, "Palette");
        for (k, v) in [("minecraft:air", 0u32), ("minecraft:stone", 1)] {
            d.push(3);
            text(&mut d, k);
            d.extend(v.to_be_bytes());
        }
        d.push(0);
        d.push(7);
        text(&mut d, "BlockData");
        d.extend(2u32.to_be_bytes());
        d.extend([1, 0, 0]);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.schem");
        std::fs::write(&p, &d).unwrap();
        let b = build(&p).unwrap();
        assert_eq!((b.size, b.cells, b.palette[1].as_str()), ([2, 1, 1], vec![1, 0], "minecraft:stone"));
        std::fs::write(&p, &d[..40]).unwrap();
        assert!(build(&p).is_err());
    }
}
