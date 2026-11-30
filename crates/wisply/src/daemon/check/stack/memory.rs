use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use wisply_memory::{DbResult, NewNote, Store};

use super::{Fact, Job, Row};
use crate::daemon::memory::recall_in;

const ASK: &str = "how do we deploy to production";
const SOURCE: &str = "bench";
const TARGET: (&str, &str, &str) = (
    "reference",
    "Deploy steps for the shop",
    "Staging comes first: make ship-staging, then wait for the smoke test. Production after that: make ship-prod. \
     Undo a bad deploy with make rollback. Never deploy on Fridays.",
);
const FACTS: [&str; 4] = ["make ship-staging", "make ship-prod", "make rollback", "Fridays"];
const AREAS: [&str; 20] = [
    "checkout",
    "cart",
    "search",
    "login",
    "invoices",
    "emails",
    "images",
    "admin panel",
    "mobile app",
    "reports",
    "payments",
    "shipping",
    "coupons",
    "reviews",
    "wishlist",
    "inventory",
    "analytics",
    "onboarding",
    "support chat",
    "settings",
];
const SHAPES: [(&str, &str, &str); 10] = [
    (
        "decision",
        "{a}: keep the cache for ten minutes",
        "The {a} pages were slow under load, a ten minute cache fixed it. Clear it with the admin button after a price change.",
    ),
    (
        "bug",
        "{a}: fixed the double submit",
        "Two fast clicks sent the {a} form twice. The button is now disabled until the server answers.",
    ),
    (
        "feedback",
        "{a}: keep the labels short",
        "The owner wants at most three words on every {a} button and no icons without text.",
    ),
    (
        "project",
        "{a}: redesign planned for spring",
        "The {a} screens get a new layout in spring. Until then only bug fixes, no new features there.",
    ),
    (
        "reference",
        "{a}: where the production logs are",
        "Production logs of {a} are in the logs folder under the service name, one file per day, kept for two weeks.",
    ),
    (
        "decision",
        "{a}: tests run before every merge",
        "The {a} tests take two minutes and must be green before a merge. Flaky ones get fixed, never skipped.",
    ),
    (
        "bug",
        "{a}: wrong time zone in exports",
        "Exports from {a} used the server time zone. They now use the time zone of the shop.",
    ),
    (
        "feedback",
        "{a}: no popups",
        "Popups in {a} annoyed the testers. Messages go into a quiet line at the top instead.",
    ),
    ("project", "{a}: who to ask", "Questions about {a} go to the team lead first, then to the channel of the area."),
    (
        "reference",
        "{a}: the numbers that matter",
        "For {a} we watch load time, error rate and how many people finish the flow.",
    ),
];

pub fn notes() -> Vec<(&'static str, String, String)> {
    let mut all: Vec<(&'static str, String, String)> = AREAS
        .iter()
        .flat_map(|a| {
            SHAPES.iter().map(move |(kind, title, body)| (*kind, title.replace("{a}", a), body.replace("{a}", a)))
        })
        .collect();
    all.insert(all.len() / 2, (TARGET.0, TARGET.1.to_string(), TARGET.2.to_string()));
    all
}

pub fn facts() -> Vec<Fact> {
    FACTS.iter().map(|f| Fact::text(f)).collect()
}

fn asked(home: &Path, notes: &[(&'static str, String, String)]) -> DbResult<(String, u128)> {
    let mut store = Store::open(home)?;
    for (kind, title, body) in notes {
        let new = NewNote { project: "", kind, title, body, source: SOURCE, session: "" };
        store.add_note(&new)?;
    }
    let t = Instant::now();
    let (list, first) = recall_in(&mut store, ASK)?;
    let ms = t.elapsed().as_millis();
    Ok((format!("{list}\n{}", first.unwrap_or_default()), ms))
}

pub fn job(base: &Path) -> Job {
    let (notes, facts) = (notes(), facts());
    let mut job = Job::new("memory", format!("\"{ASK}\", in {} saved notes", notes.len()), facts.len());
    let file: Vec<String> = notes.iter().map(|(kind, title, body)| format!("## {title} ({kind})\n{body}\n")).collect();
    job.rows.push(Row::hand("read the whole notes file", &file.join("\n"), &facts));
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    match asked(&base.join(format!("memory-{stamp}")), &notes) {
        Ok((out, ms)) => job.rows.push(Row::wisply("wisply recall + open the first note", &out, ms, &facts)),
        Err(e) => job.notes.push(format!("wisply could not open a memory ({e})")),
    }
    job.notes.push("word search only; claude-mem has no command line to measure from outside".into());
    job
}
