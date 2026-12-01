pub const MINUTES: i64 = 1440;

pub fn from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub fn weekday(day: i64) -> u8 {
    (day + 3).rem_euclid(7) as u8
}

pub fn in_month(y: i64, m: i64) -> i64 {
    let next = if m == 12 { from_civil(y + 1, 1, 1) } else { from_civil(y, m + 1, 1) };
    next - from_civil(y, m, 1)
}

pub fn date(day: i64) -> String {
    let (y, m, d) = civil(day);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn parse_date(text: &str) -> Option<i64> {
    let t = text.trim();
    let b = t.as_bytes();
    if t.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| t.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    ((1..=12).contains(&m) && (1..=in_month(y, m)).contains(&d) && y >= 1970).then(|| from_civil(y, m, d))
}

pub fn parse_clock(text: &str) -> Option<i64> {
    let t = text.trim();
    let (h, m) = t.split_once(':')?;
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m) && t.len() <= 5).then_some(h * 60 + m)
}

pub fn clock(minute: i64) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

pub fn parse_stamp(text: &str) -> Option<(i64, Option<i64>)> {
    let t = text.trim();
    match t.split_once(' ').or_else(|| t.split_once('T')) {
        Some((d, c)) => Some((parse_date(d)?, Some(parse_clock(c)?))),
        None => Some((parse_date(t)?, None)),
    }
}

pub fn today() -> (i64, i64) {
    let now = wisply_core::local_now();
    let day = parse_date(now.get(..10).unwrap_or("")).unwrap_or(0);
    (day, parse_clock(now.get(11..16).unwrap_or("")).unwrap_or(0))
}

pub fn add_months(day: i64, months: i64) -> Option<i64> {
    let (y, m, d) = civil(day);
    let total = y * 12 + (m - 1) + months;
    let (ny, nm) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    (d <= in_month(ny, nm)).then(|| from_civil(ny, nm, d))
}
