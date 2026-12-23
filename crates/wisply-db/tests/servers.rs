//! Real servers: `scripts/ci-db.sh` starts them in CI and names them in the environment.

use std::path::Path;

use wisply_db::{Ask, No, run};

fn ask(url: &str, rest: &[&str]) -> Result<String, No> {
    let words: Vec<String> = [&[url][..], rest].concat().iter().map(|w| (*w).to_string()).collect();
    let here = Path::new(".");
    run(&Ask { cwd: here, root: here, words: &words, max: Some(3), show: false, full: false })
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} names the server"))
}

/// The tables of both servers are made by CI from `servers.sql`.
fn check(url: &str, title: &str) {
    let all = ask(url, &[]).unwrap();
    assert!(all.starts_with(title), "{all}");
    assert!(all.contains("clans (1): id int"), "{all}");
    assert!(all.contains("players (4): id int") && all.contains("clan int") && all.contains(" -> clans.id"), "{all}");
    assert!(all.contains("rich (view): name varchar(16)"), "{all}");

    let one = ask(url, &["players"]).unwrap();
    for part in
        ["  name varchar(16) not null", "by_name (name, clan)", "1 | Ann | 1 | ***", "3 | Zo\u{eb} | null | null"]
    {
        assert!(one.contains(part), "{part} in\n{one}");
    }

    let rows = ask(url, &["select name, clan from players order by id"]).unwrap();
    assert_eq!(rows, "name | clan\nAnn | 1\nBob | null\nZo\u{eb} | null\n(the first 3 rows, --max N for more)");
    let no = ask(url, &["select nam from players"]).unwrap_err();
    assert!(no.what.contains("nam") && no.next.contains("name varchar(16)"), "{no:?}");
    assert!(ask(url, &["with x as (select 1 as n) select n from x"]).unwrap().ends_with("\n1"));
    // What the word list lets through, the read-only transaction of the server stops.
    assert!(ask(url, &["explain analyze delete from clans"]).is_err());
    assert_eq!(ask(url, &["select count(*) as n from clans"]).unwrap(), "n\n1");

    let wrong = url.replacen(":secret", ":wrong", 1);
    let no = ask(&wrong, &[]).unwrap_err();
    assert!(no.next.contains("password") && !no.what.contains("wrong"), "{no:?}");
}

#[test]
#[ignore = "needs a Postgres"]
fn postgres_answers() {
    let url = env("WISPLY_DB_POSTGRES");
    check(&url, "Postgres 1");
    check(&format!("{url}?sslmode=require"), "Postgres 1");
    assert!(ask(&format!("{url}?sslmode=verify-full"), &[]).is_err(), "a self-made certificate is not valid");
    let slow = ask(&url, &["select pg_sleep(20)"]).unwrap_err();
    assert!(slow.what.contains("timeout"), "{slow:?}");
    assert!(ask(&url, &["select nextval('counter')"]).unwrap_err().what.contains("read-only"));
    let odd = "select array[1,2] a, '{\"b\": 1}'::jsonb j, true t, '\\x00ff'::bytea b, (now() is null) n";
    assert_eq!(ask(&url, &[odd]).unwrap(), "a: {1,2}\nj: {\"b\": 1}\nt: t\nb: \\x00ff\nn: f");
}

#[test]
#[ignore = "needs a MariaDB"]
fn mariadb_answers() {
    let url = env("WISPLY_DB_MARIADB");
    check(&url, "MariaDB 11");
    check(&format!("{url}?ssl-mode=disabled"), "MariaDB 11");
}

#[test]
#[ignore = "needs a MySQL"]
fn mysql_answers() {
    let url = env("WISPLY_DB_MYSQL");
    check(&url, "MySQL 8");
    check(&format!("{url}?ssl-mode=required"), "MySQL 8");
    let native = env("WISPLY_DB_MYSQL_NATIVE");
    check(&native, "MySQL 8");
    check(&format!("{native}?ssl-mode=disabled"), "MySQL 8");
    let odd = "select cast('{\"b\": 1}' as json) j, b'101' + 0 b, x'00ff' x, 1.50 d, null n";
    assert_eq!(ask(&url, &[odd]).unwrap(), "j: {\"b\": 1}\nb: 5\nx: 0x00ff\nd: 1.50\nn: null");
}
