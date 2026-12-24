//! The built-in part library (`use "std"`): tested macros with defaults, embedded in the exe.

pub const SOURCE: &str = include_str!("std.forge");

/// Names of all library parts, in file order.
pub fn names() -> Vec<&'static str> {
    SOURCE
        .lines()
        .filter_map(|l| l.strip_prefix("def "))
        .map(|l| l.split(['(', ' ']).next().unwrap_or("").trim())
        .collect()
}

/// Is `word` a library part?
pub fn has(word: &str) -> bool {
    names().contains(&word)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every library part builds alone, with its defaults, without a warning, watertight,
    /// standing on the ground; and calling it without `use "std"` loads the library by itself.
    #[test]
    fn every_std_part_builds_clean() {
        let names = names();
        assert!(names.len() >= 48, "{} parts", names.len());
        for n in &names {
            assert!(crate::lang::synonym(n).is_none(), "{n} is a synonym, it can never be called");
            let src = format!("use \"std\"\npart p mat=oak\n  {n}\n");
            let (m, d) = crate::pipeline::build_model("t.forge", &src);
            assert!(d.is_empty(), "{n}: {d:?}");
            let m = m.unwrap();
            assert!(m.tri_count() > 0 && m.nodes.iter().all(|x| x.closed), "{n}");
            assert!(m.bounds.min.y.abs() < 1e-4, "{n}: min y {}", m.bounds.min.y);
            // auto-load, with values and modifiers
            let (m2, d2) = crate::pipeline::build_model("t.forge", &format!("part p\n  {n} at 1 0 0 rot 0 90 0\n"));
            assert!(d2.is_empty() && m2.is_some(), "{n} without use: {d2:?}");
        }
    }

    #[test]
    fn slats_with_a_count_below_two_stay_inside_their_width() {
        // an AI once wrote `slats 1.5 0.05 0.5` (as if w h d): n = 0.5 made a 24 m bench
        let (m, _) = crate::pipeline::build_model("t.forge", "use \"std\"\npart p\n  slats 1.5 0.05 0.5\n");
        let w = m.unwrap().bounds.size().x;
        assert!(w > 1.0 && w <= 1.5, "width {w}");
    }

    #[test]
    fn own_def_wins_over_std_and_defaults_fill_in() {
        let src = "def leg(h)\n  box 0.1 h 0.1 at 0 h/2 0\nuse \"std\"\npart p\n  leg 0.3\n  knob at 0 0.1 0.05\n  handle 0.2 at 0 0.1 0\n";
        let (m, d) = crate::pipeline::build_model("t.forge", src);
        assert!(d.is_empty(), "{d:?}");
        let m = m.unwrap();
        // the own 0.3 leg is kept (std's leg would be 0.45 with the default)
        assert!((m.bounds.size().y - 0.3).abs() < 1e-3, "{:?}", m.bounds.size());
        assert!((m.bounds.size().x - 0.2).abs() < 1e-3, "{:?}", m.bounds.size());
    }
}
