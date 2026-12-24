//! Re-sorting the first hits of a search with a second, small model (Qwen3-Reranker 0.6B), when it is installed
//! (`wisply local get rerank`). The model reads the question and each note together and says how sure it is that
//! the note answers it. Its score is mixed with the search's own order, not put in its place: alone it lost on the
//! tuning questions (93 -> 89 of 111 first), mixed it won (96) and on the held-out questions 57 of 74 instead of 55.
//! It costs about 2 to 8 s per search on a 6 GB graphics card, so it never runs without the model installed, and a
//! search waits for it at most `BUDGET`, then keeps its own order.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_memory::Hit;

use crate::daemon::local::{self, Kind};

/// Hits re-sorted: the measured gain came from the first six.
pub const TOP: usize = 6;
/// How long a search waits for the model before it keeps its own order.
pub const BUDGET: Duration = Duration::from_secs(10);
// Mix of rank and model score, chosen on the tuning questions only: 1 / (K + rank + 1) + WEIGHT * score.
const K: f64 = 10.0;
const WEIGHT: f64 = 0.03;
// Characters of a note the model reads (title and body).
pub const CHARS: usize = 600;
const SYSTEM: &str = "Judge whether the Document meets the requirements based on the Query and the Instruct provided. \
                      Note that the answer can only be \"yes\" or \"no\".";
const INSTRUCT: &str = "Given a question, find the note that answers it";

/// The judge prompt from the model card; the answer is one token, yes or no.
pub fn prompt(query: &str, doc: &str) -> String {
    format!(
        "<|im_start|>system\n{SYSTEM}<|im_end|>\n<|im_start|>user\n<Instruct>: {INSTRUCT}\n<Query>: {query}\n\
         <Document>: {doc}<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n"
    )
}

/// The note as the model reads it.
pub fn doc(title: &str, body: &str) -> String {
    format!("{title}\n{body}").chars().take(CHARS).collect()
}

/// P(yes) from the top tokens of a one-token completion (`top_logprobs` of llama-server, or `top_probs` when it
/// sends probabilities); None when neither word is among them.
pub fn yes_of(reply: &Value) -> Option<f64> {
    let first = reply.get("completion_probabilities")?.get(0)?;
    let probs = first.get("top_logprobs").or_else(|| first.get("top_probs"))?.as_array()?;
    let (mut yes, mut no) = (0.0, 0.0);
    for p in probs {
        let word = p.get("token").and_then(Value::as_str).unwrap_or("").trim().to_lowercase();
        let prob = p
            .get("logprob")
            .and_then(Value::as_f64)
            .map(f64::exp)
            .or_else(|| p.get("prob").and_then(Value::as_f64))
            .unwrap_or(0.0);
        match word.as_str() {
            "yes" => yes += prob,
            "no" => no += prob,
            _ => {}
        }
    }
    (yes + no > 0.0).then_some(yes / (yes + no))
}

/// The new order of the first hits (indexes into them), from the model's score per hit.
pub fn order(scores: &[f64]) -> Vec<usize> {
    let mixed = |i: usize| 1.0 / (K + i as f64 + 1.0) + WEIGHT * scores[i];
    let mut idx: Vec<usize> = (0..scores.len()).collect();
    idx.sort_by(|a, b| mixed(*b).total_cmp(&mixed(*a)));
    idx
}

/// Scores every note against the question on the model server at `base`, all at once; None when one fails or the
/// whole takes longer than `budget`.
fn scores(base: &str, query: &str, docs: &[String], budget: Duration) -> Option<Vec<f64>> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(budget)).build().into();
    let url = format!("{base}/completion");
    std::thread::scope(|s| {
        let asks: Vec<_> = docs
            .iter()
            .map(|d| {
                let body = json!({"prompt": prompt(query, d), "n_predict": 1, "n_probs": 20, "temperature": 0,
                                  "cache_prompt": true})
                .to_string();
                let (agent, url) = (agent.clone(), url.clone());
                s.spawn(move || {
                    let text = agent
                        .post(&url)
                        .header("Content-Type", "application/json")
                        .send(&body)
                        .ok()?
                        .body_mut()
                        .read_to_string()
                        .ok()?;
                    yes_of(&serde_json::from_str(&text).ok()?)
                })
            })
            .collect();
        asks.into_iter().map(|a| a.join().ok().flatten()).collect()
    })
}

/// Re-sorts the first hits in place when the model is installed and answers in time; says whether it did.
pub fn resort(home: &Path, query: &str, hits: &mut [Hit]) -> bool {
    if hits.len() < 2 || !local::get::installed(home, Kind::Rerank) {
        return false;
    }
    let t0 = Instant::now();
    let (send, recv) = std::sync::mpsc::channel();
    let owner = home.to_path_buf();
    let start = move || {
        let _ = send.send(local::ensure(&owner, Kind::Rerank).ok());
    };
    if std::thread::Builder::new().name("rerank-start".into()).spawn(start).is_err() {
        return false;
    }
    let Some(base) = recv.recv_timeout(BUDGET).ok().flatten() else { return false };
    let left = BUDGET.saturating_sub(t0.elapsed());
    local::flight(home, Kind::Rerank, true);
    let done = resort_on(&base, query, hits, left);
    local::flight(home, Kind::Rerank, false);
    done
}

/// Re-sorts the first `TOP` hits with the model server at `base`.
pub fn resort_on(base: &str, query: &str, hits: &mut [Hit], budget: Duration) -> bool {
    let n = hits.len().min(TOP);
    let docs: Vec<String> = hits[..n].iter().map(|h| doc(&h.note.title, &h.note.body)).collect();
    let Some(got) = scores(base, query, &docs, budget) else { return false };
    let new: Vec<Hit> = order(&got).into_iter().map(|i| hits[i].clone()).collect();
    for (slot, hit) in hits.iter_mut().zip(new) {
        *slot = hit;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_score_moves_a_hit_only_when_it_is_much_surer() {
        assert_eq!(order(&[0.5, 0.5, 0.5]), vec![0, 1, 2], "equal scores keep the search order");
        assert_eq!(order(&[0.1, 0.9, 0.2]), vec![1, 0, 2], "a far surer second hit goes first");
        assert_eq!(order(&[0.40, 0.45]), vec![0, 1], "a little surer is not enough to pass the first");
        assert_eq!(order(&[0.0, 0.0, 0.0, 0.0, 0.0, 1.0])[0], 5, "a sure sixth hit can reach the top");
    }

    #[test]
    fn yes_and_no_are_read_from_the_top_tokens() {
        let reply = json!({"completion_probabilities": [{"top_probs": [
            {"token": "yes", "prob": 0.6}, {"token": " no", "prob": 0.2}, {"token": "maybe", "prob": 0.2}]}]});
        assert!((yes_of(&reply).unwrap() - 0.75).abs() < 1e-9);
        assert_eq!(yes_of(&json!({"completion_probabilities": [{"top_probs": [{"token": "x", "prob": 1.0}]}]})), None);
        assert_eq!(yes_of(&json!({})), None);
        let logs = json!({"completion_probabilities": [{"top_logprobs": [
            {"token": "yes", "logprob": (0.3f64).ln()}, {"token": "Yes", "logprob": (0.1f64).ln()},
            {"token": "no", "logprob": (0.4f64).ln()}]}]});
        assert!((yes_of(&logs).unwrap() - 0.5).abs() < 1e-9, "the server's log probabilities, Yes counts as yes");
    }

    #[test]
    fn the_prompt_and_the_note_follow_the_model_card() {
        let p = prompt("wann release?", "5.3.0 am 21.12.");
        assert!(p.contains("<Query>: wann release?\n<Document>: 5.3.0 am 21.12.<|im_end|>"));
        assert!(p.ends_with("<think>\n\n</think>\n\n"));
        assert_eq!(doc("t", &"x".repeat(2000)).chars().count(), CHARS);
    }
}
