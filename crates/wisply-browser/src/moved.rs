//! Which tab is which. Safari gives a tab no name, only a window and a place in it, and the user opens, moves and closes
//! tabs at any time.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub window: i64,
    pub at: usize,
    pub url: String,
}

type Same<'a> = &'a dyn Fn(&Place, &Place) -> bool;

/// The place in `now` of every known tab, the surest signs first. A tab that is not in the answer is gone.
pub fn find(known: &[(u32, Place)], now: &[Place]) -> Vec<(u32, usize)> {
    let mut found: Vec<(u32, usize)> = Vec::new();
    // As many tabs with an address as before: they kept their order, whatever came between them.
    let all = left(known, &[]);
    for (id, was) in &all {
        let same = |p: &Place| p.window == was.window && p.url == was.url;
        let before: Vec<u32> = all.iter().filter(|(_, p)| same(p)).map(|(id, _)| *id).collect();
        let mut after: Vec<usize> = (0..now.len()).filter(|at| same(&now[*at])).collect();
        after.sort_by_key(|at| now[*at].at);
        if before.len() == after.len() {
            found.extend(before.iter().position(|b| b == id).map(|n| (*id, after[n])));
        }
    }
    let blank = |p: &Place| !p.url.contains("://");
    let signs: [Same; 3] =
        [&|was, is| was == is, &|was, is| was.window == is.window && was.url == is.url, &|was, is| {
            was.url == is.url && !blank(was)
        }];
    for same in signs {
        for (id, was) in left(known, &found) {
            let free = |at: &usize| !found.iter().any(|(_, taken)| taken == at);
            let near = |at: &usize| now[*at].at.abs_diff(was.at);
            let hit = (0..now.len()).filter(free).filter(|at| same(was, &now[*at])).min_by_key(near);
            found.extend(hit.map(|at| (id, at)));
        }
    }
    // What is left went to another page. It kept its place, and its order when tabs before it are gone.
    for (id, was) in left(known, &found) {
        let free: Vec<usize> = (0..now.len())
            .filter(|at| now[*at].window == was.window && !found.iter().any(|(_, taken)| taken == at))
            .collect();
        let open = left(known, &found).iter().filter(|(_, p)| p.window == was.window).count();
        let hit =
            if free.len() == open { free.first().copied() } else { free.into_iter().find(|at| now[*at].at == was.at) };
        found.extend(hit.map(|at| (id, at)));
    }
    found
}

fn left<'a>(known: &'a [(u32, Place)], found: &[(u32, usize)]) -> Vec<(u32, &'a Place)> {
    let mut left: Vec<(u32, &Place)> =
        known.iter().filter(|(id, _)| !found.iter().any(|(k, _)| k == id)).map(|(id, p)| (*id, p)).collect();
    left.sort_by_key(|(_, p)| (p.window, p.at));
    left
}

#[cfg(test)]
mod tests {
    use super::{Place, find};

    fn place(window: i64, at: usize, url: &str) -> Place {
        let url = if url.is_empty() { "about:blank".to_string() } else { format!("https://{url}/") };
        Place { window, at, url }
    }

    fn found(known: &[(u32, Place)], now: &[Place]) -> Vec<(u32, usize)> {
        let mut found = find(known, now);
        found.sort_unstable();
        found
    }

    #[test]
    fn tabs_that_stay_are_found_again() {
        let known = [(1, place(7, 0, "a")), (2, place(7, 1, "b")), (3, place(9, 0, "a"))];
        let now = [place(9, 0, "a"), place(7, 0, "a"), place(7, 1, "b")];
        assert_eq!(found(&known, &now), [(1, 1), (2, 2), (3, 0)]);
    }

    #[test]
    fn a_closed_tab_is_gone_and_the_ones_behind_it_move_up() {
        let known = [(1, place(7, 0, "a")), (2, place(7, 1, "b")), (3, place(7, 2, "c"))];
        assert_eq!(found(&known, &[place(7, 0, "b"), place(7, 1, "c")]), [(2, 0), (3, 1)]);
        assert_eq!(found(&known, &[]), []);
    }

    #[test]
    fn a_tab_that_went_to_another_page_keeps_its_place() {
        let known = [(1, place(7, 0, "a")), (2, place(7, 1, "b"))];
        assert_eq!(found(&known, &[place(7, 0, "x"), place(7, 1, "b")]), [(1, 0), (2, 1)]);
        assert_eq!(found(&known, &[place(7, 0, "x"), place(7, 1, "y")]), [(1, 0), (2, 1)]);
        // Another one was opened behind it at the same time.
        assert_eq!(found(&known, &[place(7, 0, "a"), place(7, 1, "y"), place(7, 2, "z")]), [(1, 0), (2, 1)]);
    }

    #[test]
    fn a_tab_that_was_moved_is_found_in_its_new_place() {
        let known = [(1, place(7, 0, "a")), (2, place(7, 1, "b"))];
        assert_eq!(found(&known, &[place(7, 0, "b"), place(7, 1, "a")]), [(1, 1), (2, 0)]);
        assert_eq!(found(&known, &[place(7, 0, "a"), place(8, 0, "b")]), [(1, 0), (2, 1)]);
        // Its old place has another tab now.
        assert_eq!(found(&known, &[place(7, 0, "a"), place(7, 1, "n"), place(8, 0, "b")]), [(1, 0), (2, 2)]);
    }

    #[test]
    fn an_empty_tab_is_never_looked_for_in_another_window() {
        let known = [(1, place(7, 0, ""))];
        assert_eq!(found(&known, &[place(8, 0, "")]), []);
        assert_eq!(found(&known, &[place(8, 0, ""), place(7, 0, "")]), [(1, 1)]);
    }

    #[test]
    fn two_tabs_with_the_same_address_do_not_swap() {
        let known = [(1, place(7, 0, "a")), (2, place(7, 1, "a"))];
        assert_eq!(found(&known, &[place(7, 0, "a"), place(7, 1, "a")]), [(1, 0), (2, 1)]);
        assert_eq!(found(&known, &[place(7, 0, "n"), place(7, 1, "a"), place(7, 2, "a")]), [(1, 1), (2, 2)]);
    }
}
