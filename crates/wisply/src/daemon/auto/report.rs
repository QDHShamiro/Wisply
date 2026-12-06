//! `wisply auto`: what the Weiche did, from `<home>/auto/requests.jsonl`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

#[derive(Default, Debug, PartialEq)]
pub struct Sums {
    pub requests: u64,
    pub tasks: u64,
    pub routed: u64,
    pub switched: u64,
    pub refused: u64,
    pub failed: u64,
    pub cost: f64,
    pub cost_if_opus: f64,
    pub cost_if_sonnet: f64,
    pub models: BTreeMap<String, u64>,
}

pub fn sum(text: &str) -> Sums {
    let mut s = Sums::default();
    for row in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        s.requests += 1;
        s.tasks += u64::from(row["fresh"] == true);
        let routed = row["routed"] != false;
        s.routed += u64::from(routed);
        s.switched += u64::from(row["switched"] == true);
        s.refused += u64::from(row["why"].as_str().is_some_and(|w| w.contains("retried on sonnet")));
        s.failed += u64::from(row["status"].as_u64().is_some_and(|c| c >= 400));
        for (key, into) in
            [("cost", &mut s.cost), ("cost_if_opus", &mut s.cost_if_opus), ("cost_if_sonnet", &mut s.cost_if_sonnet)]
        {
            *into += row[key].as_f64().unwrap_or(0.0);
        }
        *s.models.entry(row["model"].as_str().unwrap_or("?").to_string()).or_default() += 1;
    }
    s
}

pub fn lines(s: &Sums) -> Vec<String> {
    if s.requests == 0 {
        return vec!["nothing written down yet: Claude has not sent a request through the Weiche".into()];
    }
    let models: Vec<String> = s.models.iter().map(|(m, n)| format!("{m} {n}")).collect();
    let mut out = vec![
        format!("{} requests, {} new tasks, {} chosen by Wisply Auto", s.requests, s.tasks, s.routed),
        format!("models: {}", models.join(", ")),
        format!(
            "cost ${:.2}; the same tokens on Opus would be ${:.2}, on Sonnet ${:.2}",
            s.cost, s.cost_if_opus, s.cost_if_sonnet
        ),
    ];
    if s.routed > 0 {
        out.push(format!(
            "chosen requests: {} model switches, {} retried on Sonnet after a refusal, {} answered with an error",
            s.switched, s.refused, s.failed
        ));
    }
    out
}

pub fn run(home: &Path) -> Vec<String> {
    let text = fs::read_to_string(home.join("auto").join("requests.jsonl")).unwrap_or_default();
    let mut out = lines(&sum(&text));
    out.push(
        "the benchmark on real tasks (Auto cheaper than Opus and at least as good) has not run yet, so \"Wisply Auto\" in /model is an unproven choice: wisply config auto_pick off hides it"
            .into(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_add_up_and_a_bad_line_is_skipped() {
        let text = concat!(
            "{\"fresh\":true,\"routed\":true,\"model\":\"claude-sonnet-5-5\",\"status\":200,\"cost\":0.1,\"cost_if_opus\":0.2,\"cost_if_sonnet\":0.1,\"why\":\"x\"}\n",
            "not json\n",
            "{\"fresh\":false,\"routed\":false,\"model\":\"claude-opus-5-5\",\"status\":529,\"cost\":0.3,\"cost_if_opus\":0.3,\"cost_if_sonnet\":0.2,\"why\":\"not routed\"}\n"
        );
        let s = sum(text);
        assert_eq!((s.requests, s.tasks, s.routed, s.failed), (2, 1, 1, 1));
        assert!((s.cost - 0.4).abs() < 1e-9 && (s.cost_if_opus - 0.5).abs() < 1e-9);
        assert_eq!(lines(&s).len(), 4);
        assert_eq!(lines(&Sums::default()).len(), 1);
    }
}
