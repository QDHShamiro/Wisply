//! What the models cost at API list prices (platform.claude.com/docs/en/about-claude/pricing, 28 December 2026).

const PER: f64 = 1_000_000.0;
const WRITE_X: f64 = 1.25;
const HOUR_WRITE_X: f64 = 2.0;
/// Haiku 5.5 takes five times its price for a request whose prompt, cached part included, is longer than this.
const LONG: i64 = 100_000;
const LONG_X: f64 = 5.0;

/// Raise when a price changes: sums that are kept in dollars are then counted again.
pub const TABLE: u32 = 2;

/// Dollars per million tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate {
    pub input: f64,
    pub out: f64,
    /// Input that came from the prompt cache.
    pub read: f64,
}

const fn per_million(input: f64, out: f64, read: f64) -> Rate {
    Rate { input, out, read }
}

const HAIKU: Rate = per_million(0.1, 0.5, 0.01);

/// Part of the model's name -> price. The first that fits counts, so the longer name stands first. A bare family name
/// has the price of its newest model.
const RATES: &[(&str, Rate)] = &[
    ("fable-5-1", per_million(10.0, 50.0, 0.25)),
    ("fable-5-2", per_million(8.0, 40.0, 0.2)),
    ("fable-5", per_million(10.0, 50.0, 1.0)),
    ("fable", per_million(8.0, 40.0, 0.2)),
    ("opus-5-5", per_million(4.0, 20.0, 0.2)),
    ("opus-5-6", per_million(4.0, 20.0, 0.2)),
    ("opus-5", per_million(5.0, 25.0, 0.5)),
    ("opus-4-5", per_million(5.0, 25.0, 0.5)),
    ("opus-4-6", per_million(5.0, 25.0, 0.5)),
    ("opus-4-7", per_million(5.0, 25.0, 0.5)),
    ("opus-4-8", per_million(5.0, 25.0, 0.5)),
    ("opus-4", per_million(15.0, 75.0, 1.5)),
    ("opus", per_million(4.0, 20.0, 0.2)),
    ("sonnet-5-5", per_million(2.0, 10.0, 0.1)),
    ("sonnet-5-6", per_million(2.0, 10.0, 0.1)),
    ("sonnet-5", per_million(2.0, 10.0, 0.2)),
    ("sonnet-4", per_million(3.0, 15.0, 0.3)),
    ("sonnet", per_million(2.0, 10.0, 0.1)),
    // Up to `LONG` tokens in the prompt, see `of_request`.
    ("haiku-5-5", HAIKU),
    ("haiku-4", per_million(1.0, 5.0, 0.1)),
    ("haiku", HAIKU),
];

/// The guess for a model this table does not know.
pub const FALLBACK: Rate = per_million(3.0, 15.0, 0.3);

/// Tokens of one request, or of many of the same model.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Tokens {
    pub input: i64,
    /// Written to the prompt cache.
    pub write: i64,
    /// The part of `write` that is kept for an hour, which costs more.
    pub hour: i64,
    pub read: i64,
    pub out: i64,
}

impl Rate {
    /// One request that reads `tokens` from a warm prompt cache.
    pub fn warm(self, tokens: u64) -> f64 {
        tokens as f64 * self.read / PER
    }

    /// One request that writes `tokens` to the prompt cache again; `hour` is the one-hour cache.
    pub fn recache(self, tokens: u64, hour: bool) -> f64 {
        tokens as f64 * self.input * if hour { HOUR_WRITE_X } else { WRITE_X } / PER
    }

    /// How many times its price a request with a prompt of `prompt` tokens costs.
    pub fn long_x(self, prompt: i64) -> f64 {
        if self == HAIKU && prompt > LONG { LONG_X } else { 1.0 }
    }

    fn cost(self, t: Tokens) -> f64 {
        let written = (t.write - t.hour) as f64 * WRITE_X + t.hour as f64 * HOUR_WRITE_X;
        ((t.input as f64 + written) * self.input + t.read as f64 * self.read + t.out as f64 * self.out) / PER
    }
}

/// Nothing for a model this table has no price for.
pub fn rate(model: &str) -> Option<Rate> {
    let low = model.to_lowercase();
    RATES.iter().find(|(name, _)| low.contains(name)).map(|(_, rate)| *rate)
}

/// Dollars; a guess for a model without a known price.
pub fn cost(model: &str, tokens: Tokens) -> f64 {
    rate(model).unwrap_or(FALLBACK).cost(tokens)
}

/// Dollars of a single request, where the length of its prompt can raise the price. `cost` takes sums of many.
pub fn of_request(model: &str, tokens: Tokens, unknown: Rate) -> f64 {
    let rate = rate(model).unwrap_or(unknown);
    rate.cost(tokens) * rate.long_x(tokens.input + tokens.write + tokens.read)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MILLION: i64 = 1_000_000;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn every_model_has_its_own_price_and_an_unknown_one_a_guess() {
        let of = |model: &str| rate(model).map(|r| (r.input, r.out, r.read));
        assert_eq!(of("claude-opus-5-6"), Some((4.0, 20.0, 0.2)));
        assert_eq!(of("claude-opus-5"), Some((5.0, 25.0, 0.5)));
        assert_eq!(of("claude-opus-4-8"), Some((5.0, 25.0, 0.5)));
        assert_eq!(of("claude-opus-4-1-20250805"), Some((15.0, 75.0, 1.5)));
        assert_eq!(of("Claude-Sonnet-5-5"), Some((2.0, 10.0, 0.1)));
        assert_eq!(of("claude-sonnet-4-6"), Some((3.0, 15.0, 0.3)));
        assert_eq!(of("claude-haiku-5-5"), Some((0.1, 0.5, 0.01)));
        assert_eq!(of("claude-haiku-4-5-20251001"), Some((1.0, 5.0, 0.1)));
        assert_eq!(of("claude-fable-5-2[1m]"), Some((8.0, 40.0, 0.2)));
        assert_eq!(of("opus"), of("claude-opus-5-6"));
        assert_eq!(of("qwen3.8:27b"), None);
        assert!(near(cost("x", Tokens { read: MILLION, ..Tokens::default() }), 0.3));
    }

    #[test]
    fn a_shorter_name_never_hides_a_longer_one() {
        for (at, (name, _)) in RATES.iter().enumerate() {
            let hidden = RATES[..at].iter().find(|(earlier, _)| name.contains(earlier));
            assert!(hidden.is_none(), "{name} is never reached");
        }
    }

    #[test]
    fn an_hour_in_the_cache_costs_more_than_five_minutes() {
        let written = |hour| cost("claude-opus-5-6", Tokens { write: MILLION, hour, ..Tokens::default() });
        assert!(near(written(0), 5.0) && near(written(MILLION), 8.0) && near(written(MILLION / 2), 6.5));
        let all = Tokens { input: MILLION, write: MILLION, hour: MILLION, read: MILLION, out: MILLION };
        assert!(near(cost("claude-sonnet-5-6", all), 2.0 + 4.0 + 0.1 + 10.0));
    }

    #[test]
    fn a_long_prompt_costs_five_times_as_much_on_haiku_only() {
        let of = |model: &str, read| of_request(model, Tokens { read, out: 1000, ..Tokens::default() }, FALLBACK);
        assert!(near(of("claude-haiku-5-5", 100_000), 0.001 + 0.0005));
        assert!(near(of("claude-haiku-5-5", 200_000), 5.0 * (0.002 + 0.0005)));
        assert!(near(of("claude-haiku-4-5", 200_000), 0.02 + 0.005));
        assert!(near(of("claude-opus-5-6", 200_000), 0.04 + 0.02));
    }

    #[test]
    fn a_cold_cache_costs_many_times_a_warm_one() {
        let opus = rate("claude-opus-5-6").unwrap();
        assert!(near(opus.warm(200_000), 0.04));
        assert!(near(opus.recache(200_000, true), 1.6));
        assert!(near(opus.recache(200_000, false), 1.0));
    }
}
