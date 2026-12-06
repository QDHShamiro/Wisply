const PER: f64 = 1_000_000.0;
const WRITE_X: f64 = 1.25;
const HOUR_WRITE_X: f64 = 2.0;
const READ_X: f64 = 0.1;
const RATES: &[(&str, f64, f64)] = &[("opus", 5.0, 25.0), ("haiku", 1.0, 5.0), ("sonnet", 3.0, 15.0)];
const FALLBACK: (f64, f64) = (3.0, 15.0);

/// Dollars per million input tokens, or nothing for a model this table has no price for.
pub fn input_rate(model: &str) -> Option<f64> {
    let low = model.to_lowercase();
    RATES.iter().find(|(k, _, _)| low.contains(k)).map(|(_, rate, _)| *rate)
}

/// False for a model this table has no price for; `cost` then guesses.
pub fn known(model: &str) -> bool {
    input_rate(model).is_some()
}

pub fn cost(model: &str, input: i64, write: i64, read: i64, out: i64) -> f64 {
    let low = model.to_lowercase();
    let (rin, rout) = RATES.iter().find(|(k, _, _)| low.contains(k)).map_or(FALLBACK, |(_, i, o)| (*i, *o));
    (input as f64 * rin + write as f64 * rin * WRITE_X + read as f64 * rin * READ_X + out as f64 * rout) / PER
}

/// One request that reads `tokens` from a warm prompt cache.
pub fn warm(tokens: u64, rate: f64) -> f64 {
    tokens as f64 * rate * READ_X / PER
}

/// One request that writes `tokens` to the prompt cache again; `hour` is the one-hour cache.
pub fn recache(tokens: u64, rate: f64, hour: bool) -> f64 {
    tokens as f64 * rate * if hour { HOUR_WRITE_X } else { WRITE_X } / PER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_are_priced_and_unknown_models_fall_back() {
        assert!((cost("claude-sonnet-5-5", 1_000_000, 0, 0, 0) - 3.0).abs() < 1e-9);
        assert!((cost("claude-opus-5-5", 0, 0, 0, 1_000_000) - 25.0).abs() < 1e-9);
        assert!((cost("x", 0, 0, 1_000_000, 0) - 0.3).abs() < 1e-9);
        assert!((cost("claude-haiku-5-5", 0, 1_000_000, 0, 0) - 1.25).abs() < 1e-9);
    }

    #[test]
    fn a_cold_cache_costs_many_times_a_warm_one() {
        assert_eq!((input_rate("claude-opus-5-5"), input_rate("claude-fable-5-2")), (Some(5.0), None));
        assert!(known("Claude-Sonnet-5-5") && !known("claude-fable-5-2"));
        assert!((warm(200_000, 5.0) - 0.1).abs() < 1e-9);
        assert!((recache(200_000, 5.0, true) - 2.0).abs() < 1e-9);
        assert!((recache(200_000, 5.0, false) - 1.25).abs() < 1e-9);
    }
}
