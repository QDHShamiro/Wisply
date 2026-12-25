mod days;
mod feeds;
mod ics;
mod route;
mod rule;
mod slots;
mod store;
#[cfg(test)]
mod tests;

pub use days::{civil, parse_date};
pub use route::route;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Freq {
    pub fn word(self) -> &'static str {
        match self {
            Freq::Daily => "daily",
            Freq::Weekly => "weekly",
            Freq::Monthly => "monthly",
            Freq::Yearly => "yearly",
        }
    }

    pub fn from_word(word: &str) -> Option<Freq> {
        match word.to_ascii_lowercase().as_str() {
            "daily" => Some(Freq::Daily),
            "weekly" => Some(Freq::Weekly),
            "monthly" => Some(Freq::Monthly),
            "yearly" => Some(Freq::Yearly),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: i64,
    pub until: Option<i64>,
    pub count: Option<u32>,
    pub byday: Vec<u8>,
    pub skip: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub title: String,
    pub note: String,
    pub day: i64,
    pub from: Option<i64>,
    pub end_day: i64,
    pub to: Option<i64>,
    pub rule: Option<Rule>,
    pub source: String,
    pub todo: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occ {
    pub id: String,
    pub title: String,
    pub note: String,
    pub day: i64,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub source: String,
    pub repeat: String,
    pub todo: Option<i64>,
}
