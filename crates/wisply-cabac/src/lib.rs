use std::io::Result;

pub mod vp8;

const LONGEST: usize = 64;

pub trait CabacWriter<C> {
    fn put(&mut self, bit: bool, context: &mut C) -> Result<()>;
    fn finish(&mut self) -> Result<()>;

    fn put_unary_encoded<const N: usize>(&mut self, value: usize, contexts: &mut [C; N]) -> Result<()> {
        for i in 0..value {
            self.put(true, &mut contexts[i.min(N - 1)])?;
        }
        self.put(false, &mut contexts[value.min(N - 1)])
    }

    fn put_n_bits<const N: usize>(&mut self, bits: u64, count: usize, contexts: &mut [C; N]) -> Result<()> {
        for i in (0..count).rev() {
            self.put(bits >> i & 1 == 1, &mut contexts[i.min(N - 1)])?;
        }
        Ok(())
    }
}

pub trait CabacReader<C> {
    fn get(&mut self, context: &mut C) -> Result<bool>;

    fn get_unary_encoded<const N: usize>(&mut self, contexts: &mut [C; N]) -> Result<usize> {
        let mut value = 0;
        while self.get(&mut contexts[value.min(N - 1)])? {
            value += 1;
            if value > LONGEST {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
        }
        Ok(value)
    }

    fn get_n_bits<const N: usize>(&mut self, count: usize, contexts: &mut [C; N]) -> Result<u64> {
        let mut bits = 0;
        for i in (0..count).rev() {
            bits = bits << 1 | u64::from(self.get(&mut contexts[i.min(N - 1)])?);
        }
        Ok(bits)
    }
}
