//! A SQLite file as a project has it, asked the way the command does it.

use std::fs;
use std::path::PathBuf;

use rusqlite::Connection;
use wisply_db::{Ask, run};

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Project {
        let root = std::env::temp_dir().join(format!("wisply-db-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        Project(root)
    }

    fn ask(&self, words: &[&str]) -> Result<String, wisply_db::No> {
        let words: Vec<String> = words.iter().map(|w| (*w).to_string()).collect();
        run(&Ask { cwd: &self.0, root: &self.0, words: &words, max: None, show: false, full: false })
    }

    fn files(&self) -> Vec<String> {
        let dir = fs::read_dir(self.0.join("data")).unwrap();
        let mut names: Vec<String> = dir.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SHOP: &str = "create table clans (id integer primary key, tag text not null unique);
    create table players (uuid blob primary key, name varchar(16) not null, clan int references clans(id),
        coins real default 0, password_hash text);
    create index by_name on players (name, clan);
    create view rich as select name from players where coins > 100;
    insert into clans values (1, 'RED');
    insert into players values (x'01112131415161718191a1b1c1d1e1f1', 'Ann', 1, 150.5, '$2a$10$abc'),
        (x'02112131415161718191a1b1c1d1e1f1', 'Bob', null, 3, null);";

#[test]
fn tables_columns_and_rows_come_out_short() {
    let p = Project::new("shop");
    Connection::open(p.0.join("data/shop.db")).unwrap().execute_batch(SHOP).unwrap();
    let list = p.ask(&[]).unwrap();
    assert!(list.starts_with("1 data/shop.db  SQLite 2") && list.contains("wisply db 1 <table>"), "{list}");
    let all = p.ask(&["1"]).unwrap();
    assert_eq!(
        all,
        "SQLite shop.db, 2 tables, 1 views (rows)\nclans (1): id int key, tag text\nplayers (2): uuid blob key, name varchar(16), clan int -> clans.id, coins real, password_hash text\nrich (view): name varchar(16)"
    );
    let one = p.ask(&["shop", "Players"]).unwrap();
    for part in [
        "  name varchar(16) not null\n",
        "  coins real default 0\n",
        "by_name (name, clan)",
        "(uuid) unique",
        "01112131-4151-6171-8191-a1b1c1d1e1f1 | Ann | 1 | 150.5 | ***",
        "Bob | null | 3 | null",
        "password_hash hidden",
    ] {
        assert!(one.contains(part), "{part} in\n{one}");
    }
    // The only database of a project needs no name.
    assert_eq!(p.ask(&["select name from players order by coins desc"]).unwrap(), "name\nAnn\nBob");
    assert_eq!(p.ask(&["data/shop.db", "select count(*) n from players;"]).unwrap(), "n\n2");
}

#[test]
fn a_mistake_names_the_right_columns_and_nothing_is_written() {
    let p = Project::new("wrong");
    Connection::open(p.0.join("data/shop.db")).unwrap().execute_batch(SHOP).unwrap();
    let before = fs::read(p.0.join("data/shop.db")).unwrap();
    let no = p.ask(&["select nam from players"]).unwrap_err();
    assert!(no.what.contains("no such column: nam"), "{no:?}");
    assert!(no.next.starts_with("players: uuid blob key, name varchar(16)"), "{no:?}");
    assert_eq!(p.ask(&["1", "player"]).unwrap_err().next, "players");
    assert!(p.ask(&["1", "delete from players"]).unwrap_err().what.contains("only reads"));
    assert!(p.ask(&["1", "pragma user_version = 7"]).is_err());
    assert!(p.ask(&["2"]).unwrap_err().what.contains("no database 2"));
    assert_eq!(fs::read(p.0.join("data/shop.db")).unwrap(), before);
    assert_eq!(p.files(), ["shop.db"]);
}

#[test]
fn a_database_in_use_and_one_at_rest_leave_no_new_files() {
    let p = Project::new("wal");
    let path = p.0.join("data/live.db");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("pragma journal_mode = wal; create table t (n int); insert into t values (1)").unwrap();
    assert_eq!(p.ask(&["1", "select n from t"]).unwrap(), "n\n1");
    db.execute_batch("insert into t values (2)").unwrap();
    assert_eq!(p.ask(&["1", "select n from t"]).unwrap(), "n\n1\n2");
    drop(db);
    assert_eq!(p.files(), ["live.db"]);
    assert_eq!(p.ask(&["1", "select n from t"]).unwrap(), "n\n1\n2");
    assert_eq!(p.files(), ["live.db"]);
}

#[test]
fn a_question_without_an_end_is_stopped() {
    let p = Project::new("long");
    Connection::open(p.0.join("data/a.db")).unwrap().execute_batch("create table t (n int)").unwrap();
    let no = p.ask(&["with recursive x(n) as (select 1 union all select n + 1 from x) select count(*) from x"]);
    assert_eq!(no.unwrap_err().what, "the question took longer than 15 s");
}

#[test]
fn a_redis_next_to_the_tables_leaves_no_doubt_what_a_question_is_for() {
    let p = Project::new("both");
    Connection::open(p.0.join("data/shop.db")).unwrap().execute_batch(SHOP).unwrap();
    fs::write(p.0.join(".env"), "REDIS_URL=redis://localhost:6379/1\n").unwrap();
    let list = p.ask(&[]).unwrap();
    assert!(list.starts_with("1 REDIS_URL  Redis localhost:6379/1  .env:1\n2 data/shop.db  SQLite "), "{list}");
    assert_eq!(p.ask(&["select tag from clans"]).unwrap(), "tag\nRED");
}
