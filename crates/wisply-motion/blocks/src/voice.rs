//! How loud and how bright a recorded voice is from moment to moment, to move
//! a mouth.

use std::path::Path;

use anyhow::{Context, Result, bail};

const STEP: f32 = 1.0 / 50.0;

#[derive(Debug, Clone)]
pub struct Voice {
    pub who: usize,
    pub at: f32,
    /// How far it is open, how wide it is, and how loud the sentence is there.
    mouth: Vec<[f32; 3]>,
}

impl Voice {
    pub fn read(file: &Path, who: usize, at: f32) -> Result<Voice> {
        let b = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
        let mouth = loudness(&b).with_context(|| file.display().to_string())?;
        Ok(Voice { who, at, mouth })
    }

    pub fn long(&self) -> f32 {
        self.mouth.len() as f32 * STEP
    }

    /// The mouth at `t`, or nothing when it is not speaking: how far it is open,
    /// how wide, and how loud that part of the sentence is.
    pub fn mouth(&self, t: f32) -> Option<[f32; 3]> {
        let k = (t - self.at) / STEP;
        if k < 0.0 {
            return None;
        }
        let (i, rest) = (k as usize, k.fract());
        let here = *self.mouth.get(i)?;
        let next = self.mouth.get(i + 1).copied().unwrap_or([0.0, here[1], 0.0]);
        Some(std::array::from_fn(|n| here[n] + (next[n] - here[n]) * rest))
    }
}

fn loudness(b: &[u8]) -> Result<Vec<[f32; 3]>> {
    if b.len() < 44 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        bail!("say needs a .wav file");
    }
    let two = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let four = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let (mut i, mut kind) = (12, None);
    while i + 8 <= b.len() {
        let (name, len) = (&b[i..i + 4], four(i + 4) as usize);
        let end = (i + 8).saturating_add(len).min(b.len());
        if name == b"fmt " && end >= i + 24 {
            kind = Some((two(i + 10) as usize, four(i + 12) as f32, two(i + 22) as usize));
        } else if name == b"data" {
            let Some((ways, rate, bits)) = kind else { break };
            if !matches!(bits, 16 | 32) || ways == 0 || rate < 4000.0 {
                bail!("say needs 16 or 32 bit sound");
            }
            let one = |c: &[u8]| match bits {
                16 => i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0,
                _ => f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            };
            let frame = ways * bits / 8;
            let all: Vec<f32> = b[i + 8..end].chunks_exact(frame).map(one).collect();
            let step = (rate * STEP) as usize;
            let (open, tone) = (open(&all, step), tone(&all, step, rate));
            let mut slow = 0.0;
            return Ok(open
                .iter()
                .zip(tone)
                .map(|(o, [wide, hiss])| {
                    slow += (o - slow) * 0.13;
                    [o * (1.0 - hiss * 0.7), wide, slow]
                })
                .collect());
        }
        i = end + (len & 1);
    }
    bail!("there is no sound in it")
}

/// For each moment how wide the lips are, from round as in `o` to wide as in
/// `i`, and how much it hisses. Both come from where the sound has its force.
fn tone(all: &[f32], step: usize, rate: f32) -> Vec<[f32; 2]> {
    const LOW: [f32; 11] = [300.0, 450.0, 600.0, 800.0, 1000.0, 1250.0, 1550.0, 1900.0, 2250.0, 2650.0, 3100.0];
    const HISS: [f32; 4] = [4800.0, 5900.0, 7000.0, 8200.0];
    let force = |c: &[f32], f: f32| {
        let turn = std::f32::consts::TAU * f / rate;
        let k = 2.0 * turn.cos();
        let (mut a, mut b, mut last) = (0.0f32, 0.0f32, 0.0f32);
        for v in c {
            let next = v - 0.95 * last + k * a - b;
            (last, b, a) = (*v, a, next);
        }
        (a * a + b * b - k * a * b).max(0.0).sqrt()
    };
    let raw: Vec<[f32; 2]> = all
        .chunks(step.max(1))
        .map(|c| {
            let low = LOW.map(|f| force(c, f));
            let sum = low.iter().sum::<f32>() + 1e-6;
            let high = HISS.iter().filter(|f| **f < rate * 0.48).map(|f| force(c, *f)).sum::<f32>();
            let middle = low.iter().zip(LOW).map(|(v, f)| v * f.ln()).sum::<f32>() / sum;
            [middle, ((high * 2.0 / sum - 0.8) / 1.2).clamp(0.0, 1.0)]
        })
        .collect();
    let mut order: Vec<f32> = raw.iter().map(|v| v[0]).collect();
    order.sort_by(f32::total_cmp);
    let at = |k: usize| order.get(order.len() * k / 100).copied().unwrap_or(0.0);
    let (a, b) = (at(15), at(85));
    let (mut wide, mut hiss) = (0.5, 0.0);
    raw.iter()
        .map(|v| {
            wide += (((v[0] - a) / (b - a).max(0.05)).clamp(0.0, 1.0) - wide) * 0.45;
            hiss += (v[1] - hiss) * 0.6;
            [wide, hiss]
        })
        .collect()
}

fn open(all: &[f32], step: usize) -> Vec<f32> {
    let rms: Vec<f32> =
        all.chunks(step.max(1)).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    let mut order = rms.clone();
    order.sort_by(f32::total_cmp);
    let top = order.get(order.len() * 19 / 20).copied().unwrap_or(0.0).max(0.004);
    let mut was = 0.0;
    rms.iter()
        .map(|v| {
            let to = ((v / top - 0.12) / 0.88).clamp(0.0, 1.0).powf(0.8);
            was += (to - was) * if to > was { 0.7 } else { 0.45 };
            was
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loud_part_opens_the_mouth() {
        let rate = 8000u32;
        let px: Vec<i16> =
            (0..rate as i32).map(|i| if i < 4000 { 0 } else { ((i as f32 * 0.4).sin() * 12000.0) as i16 }).collect();
        let data: Vec<u8> = px.iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 1, 0]);
        b.extend(rate.to_le_bytes());
        b.extend((rate * 2).to_le_bytes());
        b.extend([2, 0, 16, 0]);
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        let v = Voice { who: 0, at: 1.0, mouth: loudness(&b).unwrap() };
        assert!((v.long() - 1.0).abs() < 0.05);
        assert!(v.mouth(0.5).is_none() && v.mouth(1.2).unwrap()[0] < 0.05 && v.mouth(1.8).unwrap()[0] > 0.8);
        assert!(loudness(b"no sound at all, only words of some length, more").is_err());
    }
}
