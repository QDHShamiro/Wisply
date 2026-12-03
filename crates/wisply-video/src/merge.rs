use crate::analysis::{Analysis, Moment, Step};

const JOINER: &str = " ";

fn same(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

fn near(left: Option<f64>, right: Option<f64>, seam: f64) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => (left - right).abs() <= seam,
        (None, None) => true,
        _ => false,
    }
}

fn keep_step(kept: &mut Vec<Step>, step: Step, seam: f64) {
    let twin =
        kept.iter().rev().take_while(|old| near(old.at, step.at, seam)).any(|old| same(&old.action, &step.action));
    if !twin {
        kept.push(step);
    }
}

fn keep_moment(kept: &mut Vec<Moment>, moment: Moment, seam: f64) {
    let twin =
        kept.iter().rev().take_while(|old| near(old.at, moment.at, seam)).any(|old| same(&old.text, &moment.text));
    if !twin {
        kept.push(moment);
    }
}

pub fn parts(parts: Vec<Analysis>, seam: f64) -> Option<Analysis> {
    let mut parts = parts.into_iter();
    let mut whole = parts.next()?;
    for part in parts {
        if !part.summary.is_empty() {
            whole.summary = [whole.summary.as_str(), part.summary.as_str()]
                .iter()
                .filter(|text| !text.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(JOINER);
        }
        for point in part.points {
            keep_moment(&mut whole.points, point, seam);
        }
        for step in part.steps {
            keep_step(&mut whole.steps, step, seam);
        }
        for sound in part.sounds {
            keep_moment(&mut whole.sounds, sound, seam);
        }
        whole.dropped += part.dropped;
        whole.cut |= part.cut;
    }
    Some(whole)
}

#[cfg(test)]
#[path = "merge_tests.rs"]
mod tests;
