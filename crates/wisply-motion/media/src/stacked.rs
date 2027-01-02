//! Video with transparency in one plain H.264 file: the picture on top, its
//! matte as grey below, so picture and matte can never drift apart and one
//! decoder is enough. The file name ends with `.alpha.mp4`.

use std::path::Path;

pub const SUFFIX: &str = ".alpha.mp4";

/// Crops a stacked file to its picture.
pub const PICTURE: &str = "crop=iw:ih/2:0:0";

pub fn is_stacked(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().ends_with(SUFFIX))
}

/// Stacks an I420 picture and its matte (one byte a pixel, 0..255) into an
/// I420 frame of double height.
pub fn stack(picture: &[u8], matte: &[u8], out: &mut Vec<u8>) {
    let luma = matte.len();
    let chroma = (picture.len() - luma) / 2;
    out.clear();
    out.reserve(picture.len() * 2);
    out.extend_from_slice(&picture[..luma]);
    out.extend(matte.iter().map(|&a| (16 + (u32::from(a) * 219 + 127) / 255) as u8));
    for plane in picture[luma..].chunks_exact(chroma) {
        out.extend_from_slice(plane);
        out.resize(out.len() + chroma, 128);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stacks_plane_by_plane() {
        let picture = [1, 2, 3, 4, 5, 6, 7, 8, 50, 51, 60, 61];
        let matte = [0, 255, 0, 255, 0, 255, 0, 255];
        let mut out = vec![9];
        stack(&picture, &matte, &mut out);
        assert_eq!(
            out,
            [1, 2, 3, 4, 5, 6, 7, 8, 16, 235, 16, 235, 16, 235, 16, 235, 50, 51, 128, 128, 60, 61, 128, 128]
        );
        assert!(is_stacked(Path::new("a/b.alpha.mp4")));
        assert!(!is_stacked(Path::new("a/alpha.mp4")));
    }
}
