use super::*;
use crate::schema::Mode;

fn step(at: f64, action: &str) -> Step {
    Step { at: Some(at), action: action.to_string(), ..Step::default() }
}

fn moment(at: f64, text: &str) -> Moment {
    Moment { at: Some(at), text: text.to_string() }
}

fn part(summary: &str, steps: Vec<Step>) -> Analysis {
    Analysis {
        mode: Mode::Steps,
        summary: summary.to_string(),
        points: Vec::new(),
        steps,
        sounds: Vec::new(),
        dropped: 0,
        cut: false,
    }
}

#[test]
fn nothing_to_join_gives_nothing() {
    assert_eq!(parts(Vec::new(), 20.0), None);
}

#[test]
fn a_step_repeated_at_the_seam_is_kept_once() {
    let first = part("One.", vec![step(10.0, "Open menu"), step(2095.0, "Bevel the edge")]);
    let second = part("Two.", vec![step(2101.0, "bevel the edge "), step(2200.0, "Save")]);
    let whole = parts(vec![first, second], 20.0).expect("joined");
    let actions: Vec<&str> = whole.steps.iter().map(|step| step.action.as_str()).collect();
    assert_eq!(actions, ["Open menu", "Bevel the edge", "Save"]);
    assert_eq!(whole.summary, "One. Two.");
}

#[test]
fn the_same_words_far_apart_are_two_steps() {
    let first = part("", vec![step(10.0, "Click save")]);
    let second = part("", vec![step(3000.0, "Click save")]);
    assert_eq!(parts(vec![first, second], 20.0).expect("joined").steps.len(), 2);
}

#[test]
fn sounds_points_and_flags_are_carried_over() {
    let mut first = part("", Vec::new());
    first.sounds.push(moment(2100.0, "click"));
    first.dropped = 1;
    let mut second = part("", Vec::new());
    second.sounds.push(moment(2105.0, "Click"));
    second.sounds.push(moment(2300.0, "chime"));
    second.points.push(moment(2300.0, "Saved"));
    second.dropped = 2;
    second.cut = true;
    let whole = parts(vec![first, second], 20.0).expect("joined");
    assert_eq!(whole.sounds.len(), 2);
    assert_eq!((whole.points.len(), whole.dropped, whole.cut), (1, 3, true));
}
