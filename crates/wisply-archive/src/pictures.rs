use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};

use flate2::Crc;
use lepton_jpeg::{EnabledFeatures, SingleThreadPool, decode_lepton, encode_lepton};
use preflate_rs::{PreflateConfig, preflate_whole_deflate_stream, recreate_whole_deflate_stream};
use webp::{Decoder, Encoder, PixelLayout, WebPConfig};

pub(crate) const RAW: i64 = 0;
const JPEG: i64 = 1;
const PNG: i64 = 2;

const LEVEL: i32 = 19;
const WEBP_EFFORT: f32 = 75.0;
const WEBP_METHOD: i32 = 4;
const WEBP_SIDE: usize = 16383;
const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";
const JPEG_START: &[u8] = &[0xff, 0xd8, 0xff];
const LIMIT: usize = 512 << 20;

pub(crate) fn pack(raw: &[u8]) -> Option<(i64, Vec<u8>)> {
    let how = if raw.starts_with(JPEG_START) {
        JPEG
    } else if raw.starts_with(PNG_START) {
        PNG
    } else {
        return None;
    };
    let small = catch_unwind(AssertUnwindSafe(|| if how == JPEG { jpeg(raw) } else { png(raw) })).ok()??;
    (small.len() < raw.len() && unpack(how, &small)? == raw).then_some((how, small))
}

pub(crate) fn unpack(how: i64, small: &[u8]) -> Option<Vec<u8>> {
    catch_unwind(AssertUnwindSafe(|| match how {
        RAW => Some(small.to_vec()),
        JPEG => un_jpeg(small),
        PNG => un_png(small),
        _ => None,
    }))
    .ok()?
}

fn jpeg(raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    let rules = EnabledFeatures::compat_lepton_vector_write();
    encode_lepton(&mut Cursor::new(raw), &mut out, &rules, &SingleThreadPool::default()).ok()?;
    Some(out.into_inner())
}

fn un_jpeg(small: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let rules = EnabledFeatures::compat_lepton_vector_read();
    decode_lepton(&mut Cursor::new(small), &mut out, &rules, &SingleThreadPool::default()).ok()?;
    Some(out)
}

struct Shape {
    row: usize,
    rows: usize,
    pixel: usize,
}

impl Shape {
    fn read(head: &[u8], plain: usize) -> Option<Shape> {
        let ihdr = head.get(16..29)?;
        let side = |at: usize| Some(u32::from_be_bytes(ihdr.get(at..at + 4)?.try_into().ok()?) as usize);
        let (width, rows) = (side(0)?, side(4)?);
        let pixel = match (ihdr[8], ihdr[9], ihdr[12]) {
            (8, 2, 0) => 3,
            (8, 6, 0) => 4,
            _ => return None,
        };
        let fits = (1..=WEBP_SIDE).contains(&width) && (1..=WEBP_SIDE).contains(&rows);
        let shape = Shape { row: width.checked_mul(pixel)?, rows, pixel };
        (fits && plain == rows.checked_mul(shape.row + 1)?).then_some(shape)
    }

    fn layout(&self) -> PixelLayout {
        if self.pixel == 4 { PixelLayout::Rgba } else { PixelLayout::Rgb }
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (x, y, z) = (i32::from(a), i32::from(b), i32::from(c));
    let p = x + y - z;
    let (da, db, dc) = ((p - x).abs(), (p - y).abs(), (p - z).abs());
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

fn guess(filter: u8, left: u8, up: u8, corner: u8) -> u8 {
    match filter {
        1 => left,
        2 => up,
        3 => u16::midpoint(u16::from(left), u16::from(up)) as u8,
        4 => paeth(left, up, corner),
        _ => 0,
    }
}

fn unfilter(plain: &[u8], shape: &Shape) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut filters = Vec::with_capacity(shape.rows);
    let mut pixels = vec![0; shape.row * shape.rows];
    for (y, line) in plain.chunks_exact(shape.row + 1).enumerate() {
        let filter = line[0];
        if filter > 4 {
            return None;
        }
        filters.push(filter);
        let (above, rest) = pixels.split_at_mut(y * shape.row);
        let above = y.checked_sub(1).map(|n| &above[n * shape.row..]);
        let now = &mut rest[..shape.row];
        for x in 0..shape.row {
            let left = if x < shape.pixel { 0 } else { now[x - shape.pixel] };
            let up = above.map_or(0, |a| a[x]);
            let corner = if x < shape.pixel { 0 } else { above.map_or(0, |a| a[x - shape.pixel]) };
            now[x] = line[x + 1].wrapping_add(guess(filter, left, up, corner));
        }
    }
    Some((filters, pixels))
}

fn filter(filters: &[u8], pixels: &[u8], shape: &Shape) -> Vec<u8> {
    let mut plain = Vec::with_capacity((shape.row + 1) * shape.rows);
    for (y, now) in pixels.chunks_exact(shape.row).enumerate() {
        let above = y.checked_sub(1).map(|n| &pixels[n * shape.row..]);
        let kind = filters[y];
        plain.push(kind);
        for x in 0..shape.row {
            let left = if x < shape.pixel { 0 } else { now[x - shape.pixel] };
            let up = above.map_or(0, |a| a[x]);
            let corner = if x < shape.pixel { 0 } else { above.map_or(0, |a| a[x - shape.pixel]) };
            plain.push(now[x].wrapping_sub(guess(kind, left, up, corner)));
        }
    }
    plain
}

fn webp(pixels: &[u8], shape: &Shape) -> Option<Vec<u8>> {
    let mut rules = WebPConfig::new().ok()?;
    rules.lossless = 1;
    rules.exact = 1;
    rules.quality = WEBP_EFFORT;
    rules.method = WEBP_METHOD;
    let width = (shape.row / shape.pixel) as u32;
    let out = Encoder::new(pixels, shape.layout(), width, shape.rows as u32).encode_advanced(&rules).ok()?;
    Some(out.to_vec())
}

fn un_webp(small: &[u8], shape: &Shape) -> Option<Vec<u8>> {
    let got = Decoder::new(small).decode()?;
    let want = shape.row * shape.rows;
    if got.len() == want {
        return Some(got.to_vec());
    }
    if shape.pixel != 4 || got.len() / 3 * 4 != want {
        return None;
    }
    let mut out = Vec::with_capacity(want);
    for p in got.as_chunks::<3>().0 {
        out.extend_from_slice(&[p[0], p[1], p[2], 0xff]);
    }
    Some(out)
}

#[derive(Default)]
struct Fields(Vec<u8>);

impl Fields {
    fn add(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.0.extend_from_slice(bytes);
    }
}

fn field<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, tail) = rest.split_first_chunk::<4>()?;
    let (got, tail) = tail.split_at_checked(u32::from_le_bytes(*len) as usize)?;
    *rest = tail;
    Some(got)
}

struct Parts<'a> {
    head: &'a [u8],
    sizes: Vec<u8>,
    stream: Vec<u8>,
    tail: &'a [u8],
}

fn parts(raw: &[u8]) -> Option<Parts<'_>> {
    let (mut at, mut first, mut last) = (PNG_START.len(), None, 0);
    let (mut sizes, mut stream) = (Vec::new(), Vec::new());
    while let Some(start) = raw.get(at..at + 8) {
        let len = u32::from_be_bytes(start[..4].try_into().ok()?) as usize;
        let end = at.checked_add(len)?.checked_add(12)?;
        if &start[4..] == b"IDAT" {
            first.get_or_insert(at);
            sizes.extend_from_slice(&(len as u32).to_le_bytes());
            stream.extend_from_slice(raw.get(at + 8..end - 4)?);
            last = end;
        } else if first.is_some() {
            break;
        }
        at = end;
    }
    Some(Parts { head: &raw[..first?], sizes, stream, tail: raw.get(last..)? })
}

fn png(raw: &[u8]) -> Option<Vec<u8>> {
    let p = parts(raw)?;
    let end = p.stream.len().checked_sub(4).filter(|n| *n > 2)?;
    let rules = PreflateConfig { verify_compression: false, ..PreflateConfig::default() };
    let (got, plain) = preflate_whole_deflate_stream(&p.stream[2..end], &rules).ok()?;
    let plain = plain.text();
    let (filters, body) = Shape::read(p.head, plain.len())
        .and_then(|shape| {
            let (filters, pixels) = unfilter(plain, &shape)?;
            Some((filters, webp(&pixels, &shape)?))
        })
        .map_or_else(|| Some((Vec::new(), zstd::bulk::compress(plain, LEVEL).ok()?)), Some)?;
    let mut about = Fields::default();
    about.add(p.head);
    about.add(&p.sizes);
    about.add(p.tail);
    about.add(&p.stream[..2]);
    about.add(&p.stream[end..]);
    about.add(&(plain.len() as u32).to_le_bytes());
    about.add(&filters);
    let mut out = Fields::default();
    out.add(&(about.0.len() as u32).to_le_bytes());
    out.add(&zstd::bulk::compress(&about.0, LEVEL).ok()?);
    out.add(&got.corrections);
    out.0.extend_from_slice(&body);
    Some(out.0)
}

fn number(bytes: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize).filter(|n| *n <= LIMIT)
}

fn un_png(small: &[u8]) -> Option<Vec<u8>> {
    let mut body = small;
    let size = number(field(&mut body)?)?;
    let about = zstd::bulk::decompress(field(&mut body)?, size).ok()?;
    let fixes = field(&mut body)?;
    let mut rest = about.as_slice();
    let (head, sizes, tail) = (field(&mut rest)?, field(&mut rest)?, field(&mut rest)?);
    let (start, check) = (field(&mut rest)?, field(&mut rest)?);
    let (len, filters) = (number(field(&mut rest)?)?, field(&mut rest)?);
    let plain = if filters.is_empty() {
        zstd::bulk::decompress(body, len).ok()?
    } else {
        let shape = Shape::read(head, len).filter(|s| s.rows == filters.len())?;
        filter(filters, &un_webp(body, &shape)?, &shape)
    };
    let mut stream = start.to_vec();
    stream.extend_from_slice(&recreate_whole_deflate_stream(&plain, fixes).ok()?);
    stream.extend_from_slice(check);
    let mut out = head.to_vec();
    let mut rest = stream.as_slice();
    for size in sizes.as_chunks::<4>().0 {
        let size = u32::from_le_bytes(*size);
        let (data, after) = rest.split_at_checked(size as usize)?;
        rest = after;
        let mut crc = Crc::new();
        crc.update(b"IDAT");
        crc.update(data);
        out.extend_from_slice(&size.to_be_bytes());
        out.extend_from_slice(b"IDAT");
        out.extend_from_slice(data);
        out.extend_from_slice(&crc.sum().to_be_bytes());
    }
    out.extend_from_slice(tail);
    Some(out)
}

#[cfg(test)]
mod tests {
    use image::{ExtendedColorType, ImageEncoder, codecs};

    use super::*;

    fn scene(width: usize, height: usize, pixel: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(width * height * pixel);
        for y in 0..height {
            for x in 0..width {
                let c = [(x * 3 + y) as u8, (y * 2) as u8, if x / 9 % 2 == 0 { 40 } else { 200 }, (x / 40 * 85) as u8];
                out.extend_from_slice(&c[..pixel]);
            }
        }
        out
    }

    fn png_of(width: u32, height: u32, color: ExtendedColorType, pixels: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let (level, filter) = (codecs::png::CompressionType::Best, codecs::png::FilterType::Adaptive);
        let to = codecs::png::PngEncoder::new_with_quality(&mut out, level, filter);
        to.write_image(pixels, width, height, color).unwrap();
        out
    }

    fn same(raw: &[u8], want: i64) {
        let (how, small) = pack(raw).unwrap();
        assert_eq!(how, want);
        assert!(small.len() < raw.len());
        assert_eq!(unpack(how, &small).unwrap(), raw);
    }

    #[test]
    fn a_jpeg_comes_back_bit_for_bit() {
        let mut raw = Vec::new();
        codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, 80)
            .write_image(&scene(320, 200, 3), 320, 200, ExtendedColorType::Rgb8)
            .unwrap();
        same(&raw, JPEG);
    }

    #[test]
    fn pngs_of_every_kind_come_back_bit_for_bit() {
        same(&png_of(301, 97, ExtendedColorType::Rgb8, &scene(301, 97, 3)), PNG);
        same(&png_of(200, 150, ExtendedColorType::Rgba8, &scene(200, 150, 4)), PNG);
        let mut solid = scene(200, 150, 4);
        solid.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        same(&png_of(200, 150, ExtendedColorType::Rgba8, &solid), PNG);
        same(&png_of(640, 200, ExtendedColorType::L8, &scene(640, 200, 1)), PNG);
    }

    #[test]
    fn every_filter_is_undone_and_done_again() {
        let shape = Shape { row: 12, rows: 5, pixel: 4 };
        let mut plain = Vec::new();
        for y in 0..5_u8 {
            plain.push(y);
            plain.extend((0..12_u8).map(|x| x.wrapping_mul(37).wrapping_add(y.wrapping_mul(91))));
        }
        let (filters, pixels) = unfilter(&plain, &shape).unwrap();
        assert_eq!(filters, [0, 1, 2, 3, 4]);
        assert_eq!(filter(&filters, &pixels, &shape), plain);
    }

    #[test]
    fn damaged_or_foreign_files_stay_as_they_are() {
        let raw = png_of(301, 97, ExtendedColorType::Rgb8, &scene(301, 97, 3));
        for bad in [&raw[..raw.len() / 2], &raw[..9], PNG_START, JPEG_START, b"%PDF-1.7", b""] {
            if let Some((how, small)) = pack(bad) {
                assert_eq!(unpack(how, &small).unwrap(), bad);
            }
        }
        assert!(unpack(PNG, b"nonsense").is_none());
        assert!(unpack(JPEG, b"nonsense").is_none());
        assert!(unpack(9, b"").is_none());
    }
}
