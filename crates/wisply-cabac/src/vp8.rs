use std::io::{ErrorKind, Read, Result, Write};

use super::{CabacReader, CabacWriter};

const EVEN: u16 = 1 << 15;
const EDGE: u16 = 48;
const SETTLED: u16 = 60;

#[derive(Clone, Debug)]
pub struct VP8Context {
    chance: u16,
    seen: u16,
}

impl Default for VP8Context {
    fn default() -> Self {
        VP8Context { chance: EVEN, seen: 0 }
    }
}

impl VP8Context {
    fn split(&self, low: u32, high: u32) -> u32 {
        low + ((u64::from(high - low) * u64::from(self.chance)) >> 16) as u32
    }

    fn learn(&mut self, bit: bool) {
        let goal = if bit { i32::from(u16::MAX) } else { 0 };
        let step = (goal - i32::from(self.chance)) * 2 / (2 * i32::from(self.seen) + 3);
        self.chance = (i32::from(self.chance) + step).clamp(i32::from(EDGE), i32::from(u16::MAX - EDGE)) as u16;
        self.seen = (self.seen + 1).min(SETTLED);
    }
}

fn same_top(low: u32, high: u32) -> bool {
    (low ^ high) >> 24 == 0
}

pub struct VP8Writer<W> {
    to: W,
    low: u32,
    high: u32,
}

impl<W: Write> VP8Writer<W> {
    pub fn new(to: W) -> Result<Self> {
        Ok(VP8Writer { to, low: 0, high: u32::MAX })
    }
}

impl<W: Write> CabacWriter<VP8Context> for VP8Writer<W> {
    fn put(&mut self, bit: bool, context: &mut VP8Context) -> Result<()> {
        let middle = context.split(self.low, self.high);
        if bit {
            self.high = middle;
        } else {
            self.low = middle + 1;
        }
        context.learn(bit);
        while same_top(self.low, self.high) {
            self.to.write_all(&[(self.high >> 24) as u8])?;
            self.low <<= 8;
            self.high = self.high << 8 | 0xff;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        let (low, high) = (u64::from(self.low), u64::from(self.high));
        for bytes in 0..=4u32 {
            let rest = 32 - 8 * bytes;
            let end = low.div_ceil(1 << rest) << rest;
            if end <= high {
                self.to.write_all(&(end as u32).to_be_bytes()[..bytes as usize])?;
                break;
            }
        }
        (self.low, self.high) = (0, u32::MAX);
        self.to.flush()
    }
}

pub struct VP8Reader<R> {
    from: R,
    low: u32,
    high: u32,
    at: u32,
}

impl<R: Read> VP8Reader<R> {
    pub fn new(from: R) -> Result<Self> {
        let mut reader = VP8Reader { from, low: 0, high: u32::MAX, at: 0 };
        for _ in 0..4 {
            reader.at = reader.at << 8 | reader.byte()?;
        }
        Ok(reader)
    }

    fn byte(&mut self) -> Result<u32> {
        let mut one = [0];
        loop {
            match self.from.read(&mut one) {
                Ok(_) => return Ok(u32::from(one[0])),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

impl<R: Read> CabacReader<VP8Context> for VP8Reader<R> {
    fn get(&mut self, context: &mut VP8Context) -> Result<bool> {
        let middle = context.split(self.low, self.high);
        let bit = self.at <= middle;
        if bit {
            self.high = middle;
        } else {
            self.low = middle + 1;
        }
        context.learn(bit);
        while same_top(self.low, self.high) {
            self.low <<= 8;
            self.high = self.high << 8 | 0xff;
            self.at = self.at << 8 | self.byte()?;
        }
        Ok(bit)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[derive(Clone, Debug)]
    enum Step {
        Bit(bool),
        Unary(usize),
        Bits(u64, usize),
    }

    fn pack(steps: &[Step]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut w = VP8Writer::new(&mut out).unwrap();
        let (mut one, mut many, mut bits) = context();
        for s in steps {
            match *s {
                Step::Bit(b) => w.put(b, &mut one).unwrap(),
                Step::Unary(n) => w.put_unary_encoded(n, &mut many).unwrap(),
                Step::Bits(v, n) => w.put_n_bits(v, n, &mut bits).unwrap(),
            }
        }
        w.finish().unwrap();
        out
    }

    fn context() -> (VP8Context, [VP8Context; 32], [VP8Context; 32]) {
        Default::default()
    }

    fn same(steps: &[Step]) -> usize {
        let packed = pack(steps);
        let mut r = VP8Reader::new(packed.as_slice()).unwrap();
        let (mut one, mut many, mut bits) = context();
        for (i, s) in steps.iter().enumerate() {
            match *s {
                Step::Bit(b) => assert_eq!(r.get(&mut one).unwrap(), b, "step {i}"),
                Step::Unary(n) => assert_eq!(r.get_unary_encoded(&mut many).unwrap(), n, "step {i}"),
                Step::Bits(v, n) => {
                    assert_eq!(r.get_n_bits(n, &mut bits).unwrap(), v & ((1 << n) - 1), "step {i}")
                }
            }
        }
        packed.len()
    }

    #[test]
    fn long_runs_cost_almost_nothing_and_mixed_ones_come_back() {
        assert_eq!(same(&[]), 0);
        assert!(same(&vec![Step::Bit(true); 10_000]) <= 16);
        assert!(same(&vec![Step::Bit(false); 10_000]) <= 16);
        let flips: Vec<Step> = (0..20_000).map(|i| Step::Bit(i % 97 == 0 || i % 5000 > 4990)).collect();
        assert!(same(&flips) < 400);
        let all: Vec<Step> = (0..=32).map(Step::Unary).chain((0..=32).map(|n| Step::Bits(u64::MAX, n))).collect();
        same(&all);
    }

    #[test]
    fn a_broken_file_ends_with_an_error_and_not_in_a_loop() {
        let mut r = VP8Reader::new(&[0u8; 3][..]).unwrap();
        let mut contexts: [VP8Context; 32] = Default::default();
        assert!((0..100).any(|_| r.get_unary_encoded(&mut contexts).is_err()));
    }

    proptest! {
        #[test]
        fn every_mix_comes_back(steps in prop::collection::vec(
            prop_oneof![
                any::<bool>().prop_map(Step::Bit),
                (0usize..=32).prop_map(Step::Unary),
                (any::<u64>(), 0usize..=32).prop_map(|(v, n)| Step::Bits(v, n)),
            ],
            0..400,
        )) {
            same(&steps);
        }
    }
}
