use std::sync::Arc;
use std::time::Instant;

use serde_json::{Value, json};

use super::super::api::fake::Fake;
use super::super::api::{Api, Reply};
use super::super::auth::Auth;
use super::days::{civil, clock, date, from_civil, in_month, parse_date, parse_stamp, weekday};
use super::route::hours;
use super::rule::{between, starts};
use super::slots::free;
use super::{Event, Freq, Occ, Rule, ics};

fn day(text: &str) -> i64 {
    parse_date(text).expect("date")
}

fn own(title: &str, start: &str, rule: Option<Rule>) -> Event {
    let d = day(start);
    Event {
        id: "x1".into(),
        title: title.into(),
        note: String::new(),
        day: d,
        from: None,
        end_day: d,
        to: None,
        rule,
        source: "own".into(),
        todo: None,
    }
}

fn rule(freq: Freq) -> Rule {
    Rule { freq, interval: 1, until: None, count: None, byday: Vec::new(), skip: Vec::new() }
}

fn dates(days: &[i64]) -> Vec<String> {
    days.iter().map(|d| date(*d)).collect()
}

#[test]
fn days_round_trip_and_weekdays_are_right() {
    assert_eq!(from_civil(1970, 1, 1), 0);
    assert_eq!(civil(from_civil(2026, 12, 1)), (2026, 12, 1));
    assert_eq!(weekday(day("2026-12-01")), 1);
    assert_eq!(weekday(day("2026-12-06")), 6);
    assert_eq!(in_month(2028, 2), 29);
    assert_eq!(in_month(2026, 2), 28);
    assert_eq!(parse_date("2026-02-30"), None);
    assert_eq!(parse_date("26-12-01"), None);
    assert_eq!(parse_stamp("2026-12-01 08:05").map(|(d, m)| (date(d), m)), Some(("2026-12-01".into(), Some(485))));
    assert_eq!(parse_stamp("2026-12-01T24:00"), None);
    assert_eq!(clock(485), "08:05");
}

#[test]
fn weekly_with_count_and_monthly_that_skips_short_months() {
    let mut r = rule(Freq::Weekly);
    r.count = Some(3);
    let ev = own("Sport", "2026-12-01", Some(r));
    assert_eq!(dates(&starts(&ev, day("2026-12-01"), day("2027-03-01"))), ["2026-12-01", "2026-12-08", "2026-12-15"]);
    let ev = own("Miete", "2026-01-31", Some(rule(Freq::Monthly)));
    assert_eq!(dates(&starts(&ev, day("2026-01-01"), day("2026-04-30"))), ["2026-01-31", "2026-03-31"]);
    let mut r = rule(Freq::Daily);
    r.interval = 3;
    r.until = Some(day("2026-12-10"));
    let ev = own("Tee", "2026-12-01", Some(r));
    assert_eq!(dates(&starts(&ev, day("2026-12-05"), day("2027-01-01"))), ["2026-12-07", "2026-12-10"]);
    let ev = own("Geburtstag", "2024-02-29", Some(rule(Freq::Yearly)));
    assert_eq!(dates(&starts(&ev, day("2024-01-01"), day("2029-01-01"))), ["2024-02-29", "2028-02-29"]);
}

const FEED: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a1\r\nSUMMARY:Mathe\r\nDTSTART:20261201T080000\r\nDTEND:20261201T084500\r\nRRULE:FREQ=WEEKLY;BYDAY=TU,TH\r\nEXDATE:20261203T080000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b2\r\nSUMMARY:Ferien\\, Start\r\nDTSTART;VALUE=DATE:20261222\r\nDTEND;VALUE=DATE:20261224\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c3\r\nSUMMARY:Call\r\nDTSTART:20261202T090000Z\r\nDURATION:PT30M\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:d4\r\nSUMMARY:Lang\r\n zeile\r\nDTSTART:20261205T100000\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

#[test]
fn a_school_feed_turns_into_days_with_exceptions() {
    let events = ics::parse(FEED, "schule");
    assert_eq!(events.len(), 3);
    let maths: Vec<Occ> =
        between(&events, day("2026-12-01"), day("2026-12-10")).into_iter().filter(|o| o.title == "Mathe").collect();
    assert_eq!(dates(&maths.iter().map(|o| o.day).collect::<Vec<_>>()), ["2026-12-01", "2026-12-08", "2026-12-10"]);
    assert_eq!((maths[0].from, maths[0].to), (Some(480), Some(525)));
    assert_eq!(maths[0].source, "schule");
    assert_eq!(maths[0].repeat, "weekly");
    let off: Vec<Occ> = between(&events, day("2026-12-20"), day("2026-12-31"))
        .into_iter()
        .filter(|o| o.title.starts_with("Ferien"))
        .collect();
    assert_eq!(dates(&off.iter().map(|o| o.day).collect::<Vec<_>>()), ["2026-12-22", "2026-12-23"]);
    assert_eq!(off[0].title, "Ferien, Start");
    assert_eq!(off[0].from, None);
    let call = events.iter().find(|e| e.title == "Call").expect("call");
    assert_eq!(call.to.zip(call.from).map(|(t, f)| t - f), Some(30));
}

#[test]
fn moved_and_broken_feed_lines_do_not_crash() {
    let moved = "BEGIN:VEVENT\nUID:m\nSUMMARY:Chor\nDTSTART:20261201T150000\nRRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:m\nSUMMARY:Chor (verschoben)\nRECURRENCE-ID:20261202T150000\nDTSTART:20261202T170000\nEND:VEVENT\n";
    let all = between(&ics::parse(moved, "s"), day("2026-12-01"), day("2026-12-05"));
    let names: Vec<(String, Option<i64>)> = all.iter().map(|o| (o.title.clone(), o.from)).collect();
    assert_eq!(
        names,
        [("Chor".into(), Some(900)), ("Chor (verschoben)".into(), Some(1020)), ("Chor".into(), Some(900))]
    );
    assert!(ics::parse("garbage\nBEGIN:VEVENT\nSUMMARY:x\nEND:VEVENT\nDTSTART:zzz", "s").is_empty());
    assert!(ics::parse("BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20261301T000000\nEND:VEVENT", "s").is_empty());
}

fn timed(from: i64, to: Option<i64>) -> Occ {
    Occ {
        id: "a".into(),
        title: "t".into(),
        note: String::new(),
        day: 0,
        from: Some(from),
        to,
        source: "own".into(),
        repeat: "none".into(),
        todo: None,
    }
}

#[test]
fn free_time_is_what_the_day_leaves_over() {
    let busy = [timed(600, Some(690)), timed(540, Some(600)), timed(660, Some(720))];
    let window = (480, 1320);
    assert_eq!(free(&busy, window, 30, None), [(480, 540), (720, 1320)]);
    assert_eq!(free(&busy, window, 30, Some(667)), [(720, 1320)]);
    assert_eq!(free(&[timed(1300, None)], window, 30, None), [(480, 1300)]);
    assert_eq!(free(&[], window, 30, Some(1319)), []);
    assert_eq!(hours("07:30-21:00"), (450, 1260));
    assert_eq!(hours("22:00-08:00"), (480, 1320));
    assert_eq!(hours("x"), (480, 1320));
}

fn api(tag: &str) -> (Api, String) {
    let home = std::env::temp_dir().join(format!("wisply-plan-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let api = Api { home: home.clone(), auth: Auth::new(&home), backend: Box::new(Arc::new(Fake::default())) };
    let code = api.auth.new_code("handy", Instant::now()).expect("code");
    let body = json!({"code": code, "device": "handy"}).to_string();
    let Reply::Json(200, v) = api.handle("POST", "/v1/pair", None, None, "1.1.1.1", body.as_bytes()) else {
        panic!("pair")
    };
    (api, format!("Bearer {}", v["token"].as_str().expect("token")))
}

fn call(api: &Api, auth: &str, method: &str, path: &str, body: &str) -> (u16, Value) {
    match api.handle(method, path, Some(auth), None, "p", body.as_bytes()) {
        Reply::Json(c, v) => (c, v),
        Reply::Stream(_) => (200, Value::Null),
    }
}

#[test]
fn the_phone_can_add_move_and_remove_dates() {
    let (api, h) = api("crud");
    assert!(matches!(api.handle("GET", "/v1/cal", None, None, "p", b""), Reply::Json(401, _)));
    let (code, made) =
        call(&api, &h, "POST", "/v1/cal", r#"{"title":"Zahnarzt","start":"2030-05-02 14:00","end":"15:00"}"#);
    assert_eq!(code, 201);
    let id = made["id"].as_str().expect("id").to_string();
    let (_, list) = call(&api, &h, "GET", "/v1/cal?from=2030-05-01&to=2030-05-03", "");
    assert_eq!(list["items"].as_array().map(Vec::len), Some(1));
    assert_eq!(list["items"][0]["from"], "14:00");
    assert_eq!(list["items"][0]["to"], "15:00");
    assert_eq!(list["items"][0]["editable"], true);
    let (code, moved) = call(
        &api,
        &h,
        "POST",
        &format!("/v1/cal/{id}"),
        r#"{"start":"2030-05-03 09:00","end":"09:45","repeat":"weekly"}"#,
    );
    assert_eq!((code, moved["start"].as_str()), (200, Some("2030-05-03 09:00")));
    let (_, list) = call(&api, &h, "GET", "/v1/cal?from=2030-05-01&to=2030-05-20", "");
    assert_eq!(list["items"].as_array().map(Vec::len), Some(3));
    assert_eq!(call(&api, &h, "POST", &format!("/v1/cal/{id}"), r#"{"end":"08:00"}"#).0, 400);
    assert_eq!(call(&api, &h, "POST", "/v1/cal", r#"{"title":"","start":"2030-05-02"}"#).0, 400);
    assert_eq!(call(&api, &h, "POST", "/v1/cal", r#"{"title":"x","start":"morgen"}"#).0, 400);
    assert_eq!(call(&api, &h, "POST", "/v1/cal", "kaputt").0, 400);
    assert_eq!(call(&api, &h, "GET", "/v1/cal?from=2030-05-01&to=2031-05-01", "").0, 400);
    assert_eq!(call(&api, &h, "POST", "/v1/cal/schule~abc12345", "{}").0, 403);
    assert_eq!(call(&api, &h, "POST", "/v1/cal/..%2f", "{}").0, 404);
    assert_eq!(call(&api, &h, "DELETE", &format!("/v1/cal/{id}"), "").0, 200);
    assert_eq!(call(&api, &h, "POST", &format!("/v1/cal/{id}/delete"), "").0, 404);
    let (_, list) = call(&api, &h, "GET", "/v1/cal?from=2030-05-01&to=2030-05-20", "");
    assert_eq!(list["items"].as_array().map(Vec::len), Some(0));
}

#[test]
fn a_plan_shows_free_time_and_puts_a_todo_into_it() {
    let (api, h) = api("plan");
    call(&api, &h, "POST", "/v1/cal", r#"{"title":"Zahnarzt","start":"2030-05-02 14:00","end":"15:00"}"#);
    let (code, plan) = call(&api, &h, "GET", "/v1/plan?day=2030-05-02", "");
    assert_eq!(code, 200);
    assert_eq!(plan["free"][0], json!({"from": "08:00", "to": "14:00", "minutes": 360}));
    assert_eq!(plan["free"][1]["from"], "15:00");
    assert_eq!(plan["todos"][0]["task"], "Mathe lernen");
    assert_eq!(plan["todos"][0]["planned"], false);
    let put = r#"{"todo":7,"day":"2030-05-02","from":"15:30","minutes":45}"#;
    let (code, ev) = call(&api, &h, "POST", "/v1/plan/todo", put);
    assert_eq!((code, ev["title"].as_str(), ev["end"].as_str()), (201, Some("Mathe lernen"), Some("2030-05-02 16:15")));
    let (_, plan) = call(&api, &h, "GET", "/v1/plan?day=2030-05-02", "");
    assert_eq!(plan["todos"][0]["planned"], true);
    assert_eq!(plan["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(call(&api, &h, "POST", "/v1/plan/todo", r#"{"todo":99,"day":"2030-05-02","from":"10:00"}"#).0, 404);
    assert_eq!(
        call(&api, &h, "POST", "/v1/plan/todo", r#"{"todo":7,"day":"2030-05-02","from":"23:30","minutes":60}"#).0,
        400
    );
    assert_eq!(call(&api, &h, "GET", "/v1/plan?day=heute", "").0, 400);
}
