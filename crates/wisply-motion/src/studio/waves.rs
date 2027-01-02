//! Loudness of a sound file for the timeline: 100 values a second, one byte
//! each, read once per file.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};

use super::http::Body;
use super::lock;

const RATE: usize = 4000;
const PER: usize = RATE / 100;
/// Read in parts, so a long file never sits in memory.
const PART: f64 = 120.0;

type Slot = Arc<Mutex<Option<Arc<Vec<u8>>>>>;

#[derive(Default)]
pub struct Waves {
    files: Mutex<HashMap<PathBuf, Slot>>,
}

impl Waves {
    pub fn get(&self, src: &Path) -> Result<Body> {
        let slot = lock(&self.files).entry(src.to_path_buf()).or_default().clone();
        let mut slot = lock(&slot);
        let peaks = match &*slot {
            Some(p) => p.clone(),
            None => slot.insert(Arc::new(read(src)?)).clone(),
        };
        Ok(Body::data("application/octet-stream", peaks.to_vec(), String::new()))
    }
}

fn read(src: &Path) -> Result<Vec<u8>> {
    let long = motion_media::probe(src)?.duration;
    let (mut out, mut at) = (Vec::new(), 0.0);
    while at < long {
        let part = motion_media::audio::decode_mono(src, RATE as u32, at, Some(PART)).context("no sound")?;
        out.extend(fold(&part));
        at += PART;
    }
    Ok(out)
}

fn fold(samples: &[f32]) -> impl Iterator<Item = u8> + '_ {
    samples.chunks(PER).map(|c| {
        let peak = c.iter().fold(0.0f32, |a, s| a.max(s.abs()));
        (peak.min(1.0) * 255.0) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudest_sample_counts() {
        let mut s = vec![0.0; PER * 2 + 1];
        s[3] = -1.0;
        s[PER + 5] = 0.5;
        assert_eq!(fold(&s).collect::<Vec<_>>(), [255, 127, 0]);
    }
}
