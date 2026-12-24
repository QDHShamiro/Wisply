//! What may be asked: one question that only reads. The server is told the same with a read-only transaction; this
//! catches what such a transaction still lets through, and says it before anything is sent.

use std::sync::LazyLock;

use regex::Regex;

use crate::No;

const READS: &[&str] = &["select", "with", "show", "explain", "describe", "desc", "table", "values", "pragma"];

/// Functions and clauses that read or write files, or act on the server, inside a question that only reads.
static ACTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(outfile|dumpfile|load_file|load_extension|pg_read_\w*file|pg_ls_\w+|pg_file_\w+|lo_(?:export|import|unlink|creat|create|open|put|from_bytes|truncate\w*)|lowrite|dblink\w*|pg_terminate_backend|pg_cancel_backend|pg_reload_conf|pg_rotate_logfile|pg_switch_wal|pg_promote|pg_notify|pg_stat_reset\w*|pg_logical_\w+|pg_replication_\w+|pg_create_\w+|pg_drop_\w+|pg_backup_\w+|set_config|sys_exec|sys_eval)\b|/\*M?!",
    )
    .expect("acts")
});

/// The statement without comments and with every quoted text empty, so a word in a text counts for nothing.
fn bare(sql: &str) -> String {
    let c: Vec<char> = sql.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\'' | '"' | '`' => {
                let quote = c[i];
                out.push_str("''");
                i += 1;
                while i < c.len() && c[i] != quote {
                    i += 1;
                }
                i += 1;
            }
            '-' if c.get(i + 1) == Some(&'-') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                i += 2;
                while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
                out.push(' ');
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

pub fn first_word(sql: &str) -> String {
    let text = bare(sql);
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '(');
    text.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>().to_lowercase()
}

pub fn asks(text: &str) -> bool {
    text.trim().contains(char::is_whitespace) && READS.contains(&first_word(text).as_str())
}

/// The statement to send, or why not.
pub fn reads(sql: &str) -> Result<&str, No> {
    let sql = sql.trim().trim_end_matches(|c: char| c == ';' || c.is_whitespace());
    let word = first_word(sql);
    if !READS.contains(&word.as_str()) {
        return Err(No::new(
            format!("wisply db only reads, `{word}` is not a question"),
            "a change goes through the project's own migration or tool, after the user agreed",
        ));
    }
    if bare(sql).contains(';') {
        return Err(No::new("one question per call", "wisply db 1 \"select ...\" once for each"));
    }
    if let Some(m) = ACTS.find(sql) {
        return Err(No::new(format!("wisply db only reads rows, `{}` does more", m.as_str()), "a plain select"));
    }
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_pass_and_changes_do_not() {
        for ok in [
            "select 1",
            " SELECT * from a where b = 'x; drop table y';",
            "-- note\nselect 1",
            "/* a */ (select 1) union (select 2)",
            "with x as (select 1) select * from x",
            "explain select 1",
            "PRAGMA table_info(a)",
            "select \"delete\" from t",
        ] {
            assert!(reads(ok).is_ok(), "{ok}");
        }
        for no in [
            "delete from a",
            "insert into a values (1)",
            "drop table a",
            "/* select */ update a set b = 1",
            "select 1; delete from a",
            "copy a to program 'x'",
            "commit",
            "set transaction read write",
            "select * from a into outfile '/tmp/x'",
            "select 1 /*!50000 into outfile '/tmp/x' */",
            "select pg_terminate_backend(1)",
            "select set_config('transaction_read_only', 'off', false)",
            "attach 'x' as y",
            "",
        ] {
            assert!(reads(no).is_err(), "{no}");
        }
    }

    #[test]
    fn a_question_is_told_from_a_name() {
        assert!(asks("select * from a") && asks("SHOW tables"));
        assert!(!asks("players") && !asks("shop.db") && !asks("show") && !asks("table"));
    }
}
