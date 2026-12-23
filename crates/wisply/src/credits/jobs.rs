//! What Wisply's own AI jobs spent on a credit key: one line per answer in `credits-usage.log`
//! (`<UTC time>\t<provider>\t<dollars>`), summed per month.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

const FILE: &str = "credits-usage.log";
/// above this size the lines of earlier months are dropped on the next write
const TRIM_AT: u64 = 256 * 1024;

fn line_of(at: &str, id: &str, usd: f64) -> String {
    format!("{at}\t{id}\t{usd:.6}\n")
}

pub fn record(home: &Path, at: &str, id: &str, usd: f64) {
    if !usd.is_finite() || usd <= 0.0 {
        return;
    }
    let _ = fs::create_dir_all(home);
    let path = home.join(FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() > TRIM_AT) {
        let month = &at[..at.len().min(7)];
        let keep: String = fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter(|l| l.get(..7) == Some(month))
            .map(|l| format!("{l}\n"))
            .collect();
        let _ = fs::write(&path, keep);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(line_of(at, id, usd).as_bytes());
    }
}

/// Dollars that `id` spent from `from` (`YYYY-MM-DDTHH:MM:SS`, UTC) on.
pub fn since(home: &Path, id: &str, from: &str) -> f64 {
    let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let (at, who, usd) = (p.next()?, p.next()?, p.next()?);
            (who == id && at >= from).then(|| usd.parse::<f64>().ok()).flatten()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_summed_per_provider_and_from_the_start() {
        let home = std::env::temp_dir().join(format!("wisply-credit-jobs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        record(&home, "2026-11-30T23:00:00", "gemini", 1.0);
        record(&home, "2026-12-02T10:00:00", "gemini", 0.25);
        record(&home, "2026-12-03T10:00:00", "gemini", 0.5);
        record(&home, "2026-12-03T10:00:00", "groq", 4.0);
        record(&home, "2026-12-04T10:00:00", "gemini", 0.0);
        record(&home, "2026-12-04T10:00:00", "gemini", f64::NAN);
        assert!((since(&home, "gemini", "2026-12-01T00:00:00") - 0.75).abs() < 1e-9);
        assert!((since(&home, "gemini", "2026-12-03T00:00:00") - 0.5).abs() < 1e-9);
        assert!((since(&home, "groq", "2026-12-01T00:00:00") - 4.0).abs() < 1e-9);
        assert_eq!(since(&home, "openai", "2026-12-01T00:00:00"), 0.0);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_broken_or_missing_log_counts_nothing() {
        let home = std::env::temp_dir().join(format!("wisply-credit-jobs-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(since(&home, "gemini", "2026-12-01T00:00:00"), 0.0);
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join(FILE), "junk\n2026-12-02T10:00:00\tgemini\tnope\n\t\t\n").unwrap();
        assert_eq!(since(&home, "gemini", "2026-12-01T00:00:00"), 0.0);
        let _ = fs::remove_dir_all(&home);
    }
}
