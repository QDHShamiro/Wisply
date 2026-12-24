//! Minimal ZIP writer/reader (deflate via flate2), enough for 3MF.

use std::cell::Cell;
use std::io::{Read, Write};

fn crc(data: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(data);
    c.sum()
}

/// Build a zip with deflated entries (fixed DOS time for byte-identical output).
pub fn write(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        let _ = z.write_all(data);
        let comp = z.finish().unwrap_or_default();
        let c = crc(data);
        let off = out.len() as u32;
        let hdr = |sig: u32, central: bool| {
            let mut h = Vec::new();
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes());
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // version needed
            h.extend_from_slice(&0u16.to_le_bytes()); // flags
            h.extend_from_slice(&8u16.to_le_bytes()); // deflate
            h.extend_from_slice(&0u16.to_le_bytes()); // time
            h.extend_from_slice(&0x21u16.to_le_bytes()); // date 1980-01-01
            h.extend_from_slice(&c.to_le_bytes());
            h.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra
            if central {
                h.extend_from_slice(&0u16.to_le_bytes()); // comment
                h.extend_from_slice(&0u16.to_le_bytes()); // disk
                h.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
                h.extend_from_slice(&0u32.to_le_bytes()); // external attrs
                h.extend_from_slice(&off.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend_from_slice(&hdr(0x0403_4b50, false));
        out.extend_from_slice(&comp);
        central.extend_from_slice(&hdr(0x0201_4b50, true));
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Read all entries (name, data) of a zip written by [`write`] (local headers, deflate or stored).
pub fn read(b: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16le = |o: usize| -> Result<usize, String> {
        b.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]) as usize).ok_or_else(|| "truncated".into())
    };
    let u32le = |o: usize| -> Result<usize, String> {
        b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize).ok_or_else(|| "truncated".into())
    };
    let mut o = 0;
    let mut out = Vec::new();
    while u32le(o)? == 0x0403_4b50 {
        let method = u16le(o + 8)?;
        let want_crc = u32le(o + 14)? as u32;
        let cl = u32le(o + 18)?;
        let ul = u32le(o + 22)?;
        let nl = u16le(o + 26)?;
        let el = u16le(o + 28)?;
        let name = String::from_utf8_lossy(b.get(o + 30..o + 30 + nl).ok_or("truncated")?).into_owned();
        let d = b.get(o + 30 + nl + el..o + 30 + nl + el + cl).ok_or("truncated")?;
        let data = if method == 8 {
            let mut v = Vec::with_capacity(ul);
            flate2::read::DeflateDecoder::new(d).read_to_end(&mut v).map_err(|e| e.to_string())?;
            v
        } else {
            d.to_vec()
        };
        if data.len() != ul || crc(&data) != want_crc {
            return Err(format!("{name}: bad size or crc"));
        }
        out.push((name, data));
        o += 30 + nl + el + cl;
    }
    Ok(out)
}

/// All that one package may unpack to (against zip bombs).
const MAX_UNPACKED: u64 = 512 << 20;

struct Entry {
    name: String,
    flags: u64,
    method: u64,
    crc: u32,
    packed: u64,
    size: u64,
    at: u64,
}

/// A ZIP of any program, read through its directory at the end; parts are unpacked one by one.
pub struct Zip<'a> {
    b: &'a [u8],
    files: Vec<Entry>,
    left: Cell<u64>,
}

fn le(b: &[u8], o: usize, n: usize) -> Result<u64, String> {
    let s = o.checked_add(n).and_then(|e| b.get(o..e)).ok_or("cut off zip file")?;
    Ok(s.iter().rev().fold(0, |a, x| (a << 8) | *x as u64))
}

impl<'a> Zip<'a> {
    pub fn open(b: &'a [u8]) -> Result<Self, String> {
        // the end record is followed by a comment of at most 64 kB
        let last = b.len().checked_sub(22).ok_or("not a zip file")?;
        let end = (last.saturating_sub(65_535)..=last).rev().find(|&i| b[i..].starts_with(b"PK\x05\x06"));
        let end = end.ok_or("not a zip file, or cut off")?;
        let (mut n, mut o) = (le(b, end + 10, 2)?, le(b, end + 16, 4)?);
        // zip64: the real numbers are in a second end record, found through a note before this one
        if (n == 0xffff || o == 0xffff_ffff) && end >= 20 && le(b, end - 20, 4)? == 0x0706_4b50 {
            let at = le(b, end - 12, 8)?.min(b.len() as u64) as usize;
            if le(b, at, 4)? != 0x0606_4b50 {
                return Err("broken zip directory".into());
            }
            (n, o) = (le(b, at + 32, 8)?, le(b, at + 48, 8)?);
        }
        let mut o = o.min(b.len() as u64) as usize;
        let mut files = Vec::new();
        for _ in 0..n {
            if le(b, o, 4)? != 0x0201_4b50 {
                return Err("broken zip directory".into());
            }
            let two = |k: usize| le(b, o + k, 2);
            let four = |k: usize| le(b, o + k, 4);
            let (name, extra) = (two(28)? as usize, two(30)? as usize);
            let text = b.get(o + 46..o + 46 + name).ok_or("cut off zip file")?;
            let mut big = [four(24)?, four(20)?, four(42)?];
            // zip64: the numbers that do not fit are in an extra field, in this order
            let (mut k, to) = (o + 46 + name, o + 46 + name + extra);
            while k + 4 <= to {
                let (id, len) = (le(b, k, 2)?, le(b, k + 2, 2)? as usize);
                if id == 1 {
                    let mut at = k + 4;
                    for v in big.iter_mut().filter(|v| **v == 0xffff_ffff) {
                        *v = le(b, at, 8)?;
                        at += 8;
                    }
                }
                k += 4 + len;
            }
            files.push(Entry {
                name: String::from_utf8_lossy(text).into_owned(),
                flags: two(8)?,
                method: two(10)?,
                crc: four(16)? as u32,
                packed: big[1],
                size: big[0],
                at: big[2],
            });
            o = to + two(32)? as usize;
        }
        Ok(Zip { b, files, left: Cell::new(MAX_UNPACKED) })
    }

    /// One part, `None` when it is not there. Names do not care about case.
    pub fn get(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(e) = self.files.iter().find(|e| e.name.eq_ignore_ascii_case(name)) else { return Ok(None) };
        if e.flags & 1 != 0 {
            return Err(format!("{name} is encrypted"));
        }
        let left = self.left.get().checked_sub(e.size);
        self.left.set(left.ok_or_else(|| format!("the package unpacks to more than {} MB", MAX_UNPACKED >> 20))?);
        let at = e.at.min(self.b.len() as u64) as usize;
        if le(self.b, at, 4)? != 0x0403_4b50 {
            return Err(format!("{name}: broken zip entry"));
        }
        let from = at + 30 + le(self.b, at + 26, 2)? as usize + le(self.b, at + 28, 2)? as usize;
        let to = (from as u64).checked_add(e.packed).filter(|t| *t <= self.b.len() as u64);
        let d = to.and_then(|t| self.b.get(from..t as usize)).ok_or("cut off zip file")?;
        let data = match e.method {
            0 => d.to_vec(),
            8 => {
                let mut v = Vec::with_capacity(e.size.min(d.len() as u64 * 16) as usize);
                let read = flate2::read::DeflateDecoder::new(d).take(e.size + 1).read_to_end(&mut v);
                read.map_err(|x| format!("{name}: {x}"))?;
                v
            }
            m => return Err(format!("{name}: unknown packing method {m}")),
        };
        if data.len() as u64 != e.size || crc(&data) != e.crc {
            return Err(format!("{name}: bad size or crc"));
        }
        Ok(Some(data))
    }
}
