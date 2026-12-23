//! Minimal ZIP writer/reader (deflate via flate2), enough for 3MF.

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
