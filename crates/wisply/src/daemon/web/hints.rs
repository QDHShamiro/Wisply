use wisply_core::Fail;

const EATEN: &str =
    "the shell eats `backticks` and $names inside \"...\": quote the code with '...', or wisply js --file x.js";
const TAB_REF: &str = "wisply tabs (pick a tab by its ref like t3 or a word of its title, not a number id)";
const TAB_ALL: &str = "wisply tabs --all";

const PENDING: &str = "js: the page answers, but the promise this code waits for did not end in time";
const NO_AWAIT: &str = "return what is there now instead of awaiting it, or wisply wait \"<text>\" and then js";
const STUCK: &str = "the page did not answer 'js', nor a short check after it";
const ANEW: &str = "wisply close, then wisply open <url>";
const THREW: &str = "wisply console shows what the page logged, wisply snap what is on it";
const UNREAD: &str = "fix the code, or put it in a file so the shell leaves it alone: wisply js --file x.js";

pub fn js(fail: Fail, code: &str) -> Fail {
    let text = fail.text();
    let undefined = text.contains("ReferenceError") && text.contains("is not defined");
    let next = if text.contains(" -> try:") {
        None
    } else if undefined && !code.contains('`') {
        Some(EATEN)
    } else if text.contains("js: SyntaxError:") {
        Some(UNREAD)
    } else if text.contains("js: Error:") {
        Some(THREW)
    } else {
        None
    };
    match next {
        Some(next) => Fail::hint(text.trim_start_matches("err: ").to_string(), next),
        None => fail,
    }
}

/// Whether a `js` came back without any answer: from the daemon, or from a browser that gives up earlier.
pub fn silent(fail: &Fail) -> bool {
    fail.msg.contains("did not answer 'js'") || fail.msg.starts_with("page did not answer within")
}

pub fn waited(awake: bool) -> Fail {
    if awake { Fail::hint(PENDING, NO_AWAIT) } else { Fail::uncounted(format!("err: {STUCK} -> try: {ANEW}")) }
}

/// A page that did not load in a new tab, while the session still works in the tab before.
pub fn open(fail: Fail, tab: &str, url: &str) -> Fail {
    if !fail.msg.starts_with("load failed") {
        return fail;
    }
    let place = format!("{tab} {}", super::head(url, 80));
    Fail { msg: format!("{}, commands still go to {}", fail.msg, place.trim_end()), ..fail }
}

pub fn tab_filter(f: &str) -> &'static str {
    if !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()) { TAB_REF } else { TAB_ALL }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_the_shell_ate_gets_a_quoting_hint() {
        let fail = Fail::new("js: ReferenceError: webgl2 is not defined");
        let code = "[webgl2, webgl].map(k => k).join(' ')";
        assert_eq!(js(fail, code).text(), format!("err: js: ReferenceError: webgl2 is not defined -> try: {EATEN}"));
        let kept = Fail::new("js: ReferenceError: x is not defined");
        assert_eq!(js(kept, "`a` + x").text(), "err: js: ReferenceError: x is not defined");
        let other = Fail::new("js: TypeError: y is null");
        assert_eq!(js(other, "y.z").text(), "err: js: TypeError: y is null");
    }

    #[test]
    fn what_the_code_throws_and_what_cannot_be_read_name_a_next_step() {
        let threw = js(Fail::new("js: Error: boom"), "throw new Error('boom')");
        assert_eq!(threw.text(), format!("err: js: Error: boom -> try: {THREW}"));
        let unread = js(Fail::new("js: SyntaxError: Unexpected end of input"), "1 +");
        assert_eq!(unread.text(), format!("err: js: SyntaxError: Unexpected end of input -> try: {UNREAD}"));
    }

    #[test]
    fn js_without_an_answer_says_whether_the_page_or_the_promise_is_stuck() {
        assert!(silent(&Fail::uncounted("err: browser did not answer 'js' within 25s")));
        assert!(silent(&Fail::new("page did not answer within 20s")));
        assert!(!silent(&Fail::new("js: Error: the page did not answer within 5s")));
        assert!(!silent(&Fail::uncounted("err: browser did not answer 'snap' within 30s")));
        let promise = waited(true);
        assert!(promise.counted && promise.text() == format!("err: {PENDING} -> try: {NO_AWAIT}"));
        let page = waited(false);
        assert!(!page.counted && page.text() == format!("err: {STUCK} -> try: {ANEW}"));
    }

    #[test]
    fn a_new_tab_that_did_not_load_names_the_tab_still_in_use() {
        let refused = || Fail::new("load failed: net::ERR_CONNECTION_REFUSED (localhost:3000)");
        assert_eq!(
            open(refused(), "t1", "https://example.com/").text(),
            "err: load failed: net::ERR_CONNECTION_REFUSED (localhost:3000), commands still go to t1 https://example.com/"
        );
        assert!(open(refused(), "t1", "").text().ends_with(", commands still go to t1"));
        assert_eq!(open(Fail::new("no browser"), "t1", "").text(), "err: no browser");
    }

    #[test]
    fn a_number_as_tab_filter_names_the_tab_refs() {
        assert_eq!(tab_filter("1533544133417893970"), TAB_REF);
        assert_eq!(tab_filter("github"), TAB_ALL);
        assert_eq!(tab_filter(""), TAB_ALL);
    }
}
