//! The words of the prompt pyramid: which prompt asks for a new build, and which Bash command
//! writes files, looks around or checks the work.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

const HEAD: usize = 600;
const MIN_WORDS: usize = 4;
const SHORT_WORDS: usize = 8;
const LONG_WORDS: usize = 10;
const CHECK_CHARS: usize = 4;
const SEGMENT: &str =
    r"(?:^|[;\n(|]|&&)\s*(?:(?:then|do|else)\s+)?(?:\w+=\S*\s+)*(?:rtk\s+)?(?:sudo\s+)?(?:timeout\s+\S+\s+)?";
const WISPLY: &str = r"(?:\S*[/\\])?wisply(?:\.exe)?";
const WORD: &str = r#"(?:"[^"\n]*"|'[^'\n]*'|[^\s"';&|()<>])+"#;
const FILLER: [&str; 34] = [
    "ein", "eine", "einen", "einem", "nen", "ne", "mir", "uns", "mal", "bitte", "noch", "kurz", "den", "die", "das",
    "der", "dem", "mein", "meine", "meinen", "neue", "neuen", "neues", "neuer", "a", "an", "the", "me", "us", "my",
    "new", "please", "quick", "small",
];
const THING: &str = concat!(
    r"(?:apps?|webapps?|websites?|webseiten?|homepage|landingpages?|seiten?|pages?|sites?|shops?|stores?|plugins?|",
    r"mods?|bots?|chatbots?|tools?|skripte?|scripts?|programme?|programs?|features?|funktion(?:en)?|functions?|",
    r"befehle?|commands?|guis?|menüs?|menus?|ui|dashboards?|apis?|endpoints?|server|systeme?|systems?|spiele?|games?|",
    r"modus|modes?|extensions?|erweiterung(?:en)?|widgets?|komponenten?|components?|formulare?|forms?|editor|",
    r"generator|cli|library|bibliothek|services?|dienste?|backend|frontend|integration(?:en|s)?|workflows?|pipelines?|",
    r"automation|automatisierung|hooks?|skills?|overlays?|launcher|add-?ons?|templates?|vorlagen?|layouts?|",
    r"animation(?:en|s)?|chat|login|panels?|scoreboards?|hologram(?:me|s)?|npcs?|quests?|arenas?|portfolio|blog|",
    r"rechner|calculator|präsentation(?:en)?|presentations?|datapacks?|resourcepacks?|texturepacks?|",
    r"timer|tracker|planer|planner|erinnerer|konverter|converter|quiz|kalender|calendars?|checker|",
    r"manager|verwaltung|viewer|player|uhr|clock|counter|zähler)",
);

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pyramid pattern")
}

static NOT_TYPED: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\[SYSTEM NOTIFICATION|<task-notification>|^\s*<[a-z][a-z0-9]*(?:-[a-z0-9]+)+[\s>]|^\s*This session is being continued from a previous conversation",
    )
});
static BUILD: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)(?:^|\s)/feature-god\b|\b(?:",
        r"(?:ein|auf|nach|aus)?bau(?:e|st|t|en)?|erstell(?:e|st|t|en)?|implementier(?:e|st|t|en)?|",
        r"programmier(?:e|st|t|en)?|entwick(?:le|elst|elt|eln)|gestalte(?:n|st|t)?|designe(?:n|st|t)?|",
        r"mach(?:e|st)?\s+(?:mir|uns)\s+(?:mal\s+)?(?:ein|eine|einen|nen|ne)|füg(?:e|st|t)?\s+(?:\S+\s+){0,6}?hinzu|",
        r"hinzufüg(?:e|en|st|t)|build(?:s|ing)?|create|creating|implement(?:s|ing)?|develop(?:s|ing)?|",
        r"design(?:s|ing)?\s+(?:a|an|me|us|new)|make\s+(?:me|us)\s+(?:a|an)|",
        r"add(?:s|ing)?\s+(?:a|an|new|support|the\s+(?:ability|option))",
        r")\b",
    ))
});
static WANT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        concat!(
            r"(?i)\b(?:(?:(?:schreib(?:e|st)?|write)(?:\s+(?:mir|uns|me|us))?\s+(?:ein|eine|einen|nen|ne|a|an|new|neue[snmr]?)|",
            r"ich\s+(?:will|möchte|brauche|hätte\s+gerne?)\s+(?:ein|eine|einen|nen|ne)|i\s+(?:want|need|would\s+like)\s+(?:a|an)|",
            r"set\s+up\s+(?:a|an))\s+(?:\S+\s+){{0,2}}?\w*{thing}|neue[sn]?\s+(?:funktion|feature)|new\s+feature)\b",
        ),
        thing = THING
    ))
});
static FOR_ME: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:bau(?:e|st)?|mach(?:e|st)?|erstell(?:e|st)?|programmier(?:e|st)?|build|make|create|code)\s+",
        r"(?:mir|uns|me|us)\s+(?:mal\s+)?(?:schnell\s+|quickly\s+)?(?:ein|eine|einen|nen|ne|a|an)\b",
    ))
});
static THINGS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)\b\w*{THING}\b")));
static NOT_BUILD: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:fix(?:e|en|t|es|ed|ing)?|bug(?:s|fix)?|fehler|kaputt|broken|crash(?:t|es|ed)?|errors?|debug\w*|",
        r"warum|wieso|weshalb|why|erklär\w*|explain\w*|deploy\w*|commit\w*|push(?:e|en)?|merge\w*|install\w*|",
        r"update\w*|upgrade\w*|lösch\w*|delete\w*|entfern\w*|remove\w*|review\w*|prüf\w*|recherchier\w*|",
        r"übersetz\w*|translate\w*|umbenenn\w*|rename\w*|revert\w*|rollback|refactor\w*|optimier\w*|optimi[sz]e\w*|",
        r"verbesser\w*|improve\w*)\b",
    ))
});
static QUESTION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)^\W*(?:wie|was|warum|wieso|weshalb|wo|wann|welche[srnm]?|gibt\s+es|ist|sind|how|what|why|where|when|which|is|are|does|do\s+you)\b",
    )
});
/// "sende mir einen Link ...": the answer is something found, whatever is built later on.
static FETCH: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^\W*(?:sende?|schick(?:e|st)?|zeige?|suche?|finde?|send|show|search)\b"));
static PRONOUN: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)^\W*(?:bau\w*|mach\w*|erstell\w*|build|create|implement\w*)\s+(?:das|es|dies|this|that|it)\b")
});
static SMALL: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)^(?:ordner|folder|verzeichnis|directory|branch|commit|notiz|todo|termin|erinnerung|reminder|alias|",
        r"backup|zip|link|issue|ticket|tag|release|screenshot|pr|gist|kopie|copy|symlink|shortcut|verknüpfung|",
        r"liste|list|übersicht|overview|zusammenfassung|summary|nachricht|message|mail|e-mail|email|kaffee|coffee|",
        r"plan|vorschlag|suggestion|beispiel|example|tabelle|table)$",
    ))
});
static SKIP: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:ohne\s+(?:rück)?fragen|keine\s+(?:rück)?fragen|frag\s+(?:mich\s+)?nicht|nicht\s+(?:nach|rück)?fragen|",
        r"einfach\s+(?:machen|bauen|loslegen)|mach\s+einfach|wie\s+(?:besprochen|geplant|abgesprochen|vereinbart)|",
        r"just\s+(?:do|build)\s+it|no\s+questions|don'?t\s+ask|without\s+(?:asking|questions)|skip\s+the\s+questions|",
        r"as\s+(?:discussed|planned|agreed))\b|^\W*(?:schnell|quick(?:ly)?|fast)\b|\b(?:schnell|quick(?:ly)?)\W*$",
    ))
});
static LOOKS: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        concat!(
            r"(?i){seg}(?:grep|rg|find|fd|ls|dir|tree|cat|head|tail|less|wc|sed\s+-n|type|get-content|select-string|",
            r"gh\s+(?:pr|issue|repo|api|search|run|release)|curl|wget|git(?:\s+-C\s+\S+)*\s+(?:log|show|diff|status|blame|grep|ls-files)|",
            r"{wisply}\s+(?:recall|code|research|read|watch|listen|pyramid|example|text|snap|todo|peek|more|fetch|search|open))\b",
        ),
        seg = SEGMENT,
        wisply = WISPLY
    ))
});
static CHECKS: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        concat!(
            r"(?i){seg}(?:cargo\s+(?:\+\S+\s+)?(?:test|nextest|check|clippy|build|run)|",
            r"(?:npm|pnpm|yarn|bun)\s+(?:test|t|lint|build|run\s+\S*(?:test|check|lint|build|verify|e2e)\S*)|",
            r"npx\s+(?:--no-install\s+)?(?:vitest|jest|tsc|eslint|playwright|cypress)|pytest|python3?\s+-m\s+(?:pytest|unittest|mypy)|",
            r"vitest|jest|tsc|eslint|ruff|mypy|mvnw?\s+(?:\S+\s+)*?(?:test|verify|package|compile|install)|",
            r"(?:\./)?gradlew?(?:\.bat)?\s+(?:\S+\s+)*?(?:test|build|check)|go\s+(?:test|build|vet)|dotnet\s+(?:test|build)|",
            r"make|ctest|node\s+--test|deno\s+test|swift\s+test|zig\s+build|",
            r"(?:bash|sh|python3?|py|pwsh|powershell|node)\s+(?:-\S+\s+)*\S*(?:check|test|verify|lint|probe)\S*|",
            r"\S*(?:check|test|verify|lint|probe)\S*\.(?:sh|py|ps1|bat|cmd|js|mjs)|",
            r"{wisply}\s+(?:lint|selftest|think|proof|shot|expect))\b",
        ),
        seg = SEGMENT,
        wisply = WISPLY
    ))
});
static WRITES: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        concat!(
            r"(?i){seg}(?:sed\s+(?:-\S+\s+)*-i|perl\s+(?:-\S+\s+)*-i|set-content|add-content|out-file|new-item|",
            r"git(?:\s+-C\s+\S+)*\s+(?:commit|push|apply|am|restore|reset|rebase|merge|cherry-pick|stash|checkout\s+--)|",
            r"cargo\s+(?:new|init|add)|(?:npm|pnpm|yarn|bun)\s+(?:init|create|add)|npx\s+create-|patch|unzip|tar\s+-?x\w*)\b",
        ),
        seg = SEGMENT
    ))
});
static MOVES: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i){SEGMENT}(cp|mv|rm|touch|ln)\s+([^;&|\n]*)")));
static INTO_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"(?:git|unzip|tar)\b[^;&|\n]*?\s-[Cd]\s+({WORD})")));
static TEE: LazyLock<Regex> = LazyLock::new(|| re(r"(?:^|\|)\s*tee\s+((?:-\S+\s+)*)([^\s;&|]+)"));
static REDIRECT: LazyLock<Regex> = LazyLock::new(|| re(r#"(?:^|[^<>&0-9=\-])>>?\s*("[^"]*"|'[^']*'|[^\s;&|<>()]+)"#));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r#""(?:[^"\\]|\\.)*"|'[^']*'"#));
static WORDS: LazyLock<Regex> = LazyLock::new(|| re(WORD));
static STREAMS: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"\d*[<>]+\s*(?:{WORD})?")));
static SETS: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"(?:^|[;\n&|(])\s*(?:export\s+)?([A-Za-z_]\w*)=(\$\([^)\n]*\)|(?:{WORD})?)")));
static USES: LazyLock<Regex> = LazyLock::new(|| re(r"\$(?:\{([A-Za-z_]\w*)\}|([A-Za-z_]\w*))"));
static CHANGES_FOLDER: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"{SEGMENT}(?:cd|pushd|popd)\b(?:[^\S\n]+({WORD}))?")));
static OWN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i){SEGMENT}{WISPLY}\s[^;&|\n]*")));
static CHECK_SAID: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:check|test|verif|pr(?:ü|ue)f|kontroll)\w*:?"));
static AGREED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i){SEGMENT}{WISPLY}\s+pyramid\s+ok\s+([^\n]+)")));
static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i){SEGMENT}(?:\S*[/\\])?(?:python[0-9.]*|py|node|deno|bun|ruby|php|pwsh|powershell)(?:\.exe)?(?:\s|$)"
    ))
});
static SCRIPT_WRITES: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r#"\bopen\s*\(.{0,200}?,\s*(?:mode\s*=\s*)?['"][rbt]?[wax][bt]?\+?['"]|\.(?:write_text|write_bytes|touch)\s*\(|"#,
        r"\b(?:os|shutil|fs|fsp|FileUtils|File)\.(?:promises\.)?\w*(?:[wW]rite|[aA]ppend|[cC]opy|[mM]ove|[rR]ename|",
        r"[rR]eplace|[rR]emove|[uU]nlink|rmtree|rm|cp|touch)\w*\s*\(|",
        r"\b(?:writeFileSync|appendFileSync|createWriteStream|edit)\s*\(",
    ))
});
static POWERSHELL: LazyLock<Regex> =
    LazyLock::new(|| re(&format!(r"(?i){SEGMENT}(?:\S*[/\\])?(?:pwsh|powershell)(?:\.exe)?(?:\s|$)")));
static POWERSHELL_WRITES: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"(?i)\b(?:set-content|add-content|out-file|new-item|copy-item|move-item|remove-item)\b|",
        r"\[(?:system\.)?io\.file\]::(?:write|append|copy|move|delete)",
    ))
});
static DOUBLE: LazyLock<Regex> = LazyLock::new(|| re(r#""([^"\n]*)""#));
static SINGLE: LazyLock<Regex> = LazyLock::new(|| re(r"'([^'\n]*)'"));
static PATHISH: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\S*[\w~.$%:}-][/\\]+[\w.$%{~-]\S*$|^[\w.-]+\.[A-Za-z0-9]{1,6}$"));

fn head(text: &str) -> String {
    text.chars().take(HEAD).collect()
}

/// Typed by the user, not a notification or a summary that Claude Code sends as a prompt.
pub fn typed(prompt: &str) -> bool {
    let head = head(prompt);
    !head.trim().is_empty() && !NOT_TYPED.is_match(&head)
}

/// A prompt that wants to know something and changes nothing.
#[allow(dead_code)] // only wisply-full looks names up before the AI starts
pub fn question(prompt: &str) -> bool {
    static EXPLAIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:erklär\w*|explain|wer|who)\b"));
    let head = head(prompt);
    QUESTION.is_match(&head) || EXPLAIN.is_match(&head)
}

/// The first word after the verb that names the object, past articles and small words.
fn object(rest: &str) -> Option<String> {
    rest.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .find(|w| !w.is_empty() && !FILLER.contains(&w.as_str()))
}

/// A prompt that asks for something new to be built, not a fix, a question or a small chore.
pub fn build_task(prompt: &str) -> bool {
    let head = head(prompt);
    let words = head.split_whitespace().count();
    if words < MIN_WORDS || NOT_TYPED.is_match(&head) || QUESTION.is_match(&head) || FETCH.is_match(&head) {
        return false;
    }
    let Some(verb) = BUILD.find(&head).or_else(|| WANT.find(&head)) else { return false };
    if NOT_BUILD.find(&head).is_some_and(|m| m.start() < verb.start()) {
        return false;
    }
    if object(&head[verb.end()..]).is_some_and(|w| SMALL.is_match(&w)) {
        return false;
    }
    let thing = THINGS.is_match(&head);
    if words < SHORT_WORDS && !thing && PRONOUN.is_match(&head) {
        return false;
    }
    // "bau mir einen Pomodoro-Timer": a build for the user names its object, however short.
    thing || words >= LONG_WORDS || FOR_ME.is_match(&head)
}

/// The user said to go ahead without questions, or that it was already talked through.
pub fn skipped(prompt: &str) -> bool {
    SKIP.is_match(head(prompt).trim())
}

/// The file an edit tool changes.
pub fn edited_path(input: &Value) -> Option<&str> {
    ["file_path", "notebook_path", "path"].iter().find_map(|k| input[*k].as_str()).filter(|p| !p.is_empty())
}

/// Places that are not the work itself: temp files, scratchpads, plans and memory notes.
pub fn aside(path: &str) -> bool {
    let p = path.trim_matches(|c| c == '"' || c == '\'').replace('\\', "/").to_lowercase();
    let inside = ["/tmp/", "/temp/", "scratchpad", "/.wisply/", "/.claude/plans/", "/.claude/projects/", "/dev/null"];
    let starts = ["/tmp", "$tmp", "${tmp", "$temp", "${temp", "$env:temp", "%temp%", "~/.wisply", "$home/.wisply"];
    inside.iter().any(|part| p.contains(part))
        || starts.iter().any(|s| p.starts_with(s))
        || matches!(p.as_str(), "nul" | "$null" | "/dev/stdout" | "/dev/stderr")
}

/// The command without heredoc bodies, without its own wisply calls, and with the shell signs
/// inside quotes made harmless.
fn bare(command: &str) -> String {
    let mut lead = String::new();
    for line in command.split_inclusive('\n') {
        lead.push_str(line);
        if line.contains("<<") {
            break;
        }
    }
    let calm = QUOTED.replace_all(&lead, |c: &Captures| c[0].replace(['>', '<', '|', ';', '&', '(', ')', '\n'], "_"));
    OWN.replace_all(&calm, "\n").into_owned()
}

fn unquoted(word: &str) -> String {
    word.replace(['"', '\''], "")
}

/// The variables the command sets itself. A name that gets two values stays unknown.
fn variables(bare: &str) -> HashMap<String, Option<String>> {
    let mut known: HashMap<String, Option<String>> = HashMap::new();
    for c in SETS.captures_iter(bare) {
        let value = match &c[2] {
            made if made.contains("mktemp") => Some("/tmp/made".to_string()),
            output if output.starts_with("$(") => None,
            text => Some(filled(&unquoted(text), &known).replace(' ', "_")),
        };
        let same = known.get(&c[1]).is_none_or(|old| *old == value);
        known.insert(c[1].to_string(), value.filter(|_| same));
    }
    known
}

/// The text with the known variables put in; `$HOME` and other unknown ones stay as they are.
fn filled(text: &str, known: &HashMap<String, Option<String>>) -> String {
    let value = |c: &Captures| {
        let name = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
        known.get(name).cloned().flatten().unwrap_or_else(|| c[0].to_string())
    };
    USES.replace_all(text, value).into_owned()
}

/// A path under the current folder, as far as its text tells.
fn below(path: &str) -> bool {
    let p = unquoted(path).replace('\\', "/");
    !p.is_empty()
        && !p.starts_with(['/', '~', '$', '%', '-'])
        && p.as_bytes().get(1) != Some(&b':')
        && !p.split('/').any(|step| step == "..")
}

/// The command cut wherever it changes its folder; true = that part runs in a temp place. The end
/// of a subshell brings the folder before it back.
fn parts(bare: &str) -> Vec<(bool, &str)> {
    let mut moves = CHANGES_FOLDER
        .captures_iter(bare)
        .filter_map(|c| Some((c.get(0)?.end(), c.get(1).map_or("", |m| m.as_str()))))
        .peekable();
    let (mut all, mut outer, mut temp, mut from) = (Vec::new(), Vec::new(), false, 0);
    for (at, sign) in bare.char_indices().chain([(bare.len(), ' ')]) {
        while let Some((end, target)) = moves.next_if(|(end, _)| *end <= at) {
            all.push((temp, &bare[from..end]));
            from = end;
            temp = aside(target) || target.contains("mktemp") || (temp && below(target));
        }
        if sign == '(' {
            outer.push(temp);
        } else if sign == ')' {
            all.push((temp, &bare[from..at]));
            from = at;
            temp = outer.pop().unwrap_or(temp);
        }
    }
    all.push((temp, &bare[from..]));
    all
}

/// The text up to the end of the simple command it starts in.
fn one_command(text: &str) -> &str {
    text.split([';', '&', '|', '\n']).next().unwrap_or_default()
}

/// The words of one simple command without its flags and redirects.
fn arguments(text: &str) -> Vec<String> {
    let own = STREAMS.replace_all(one_command(text), " ");
    WORDS.find_iter(&own).map(|w| w.as_str().to_string()).filter(|w| !w.starts_with('-')).collect()
}

/// One part of a command changes a file outside the temp places.
fn part_writes(part: &str, temp: bool) -> bool {
    let outside = |word: &str| !aside(word) && !(temp && below(word));
    let changes = |m: regex::Match| {
        let words = arguments(&part[m.end()..]);
        let tool = m.as_str().to_lowercase();
        let whole = m.end() + one_command(&part[m.end()..]).len();
        if let Some(c) = INTO_FOLDER.captures(&part[m.start()..whole]) {
            return outside(&c[1]);
        }
        if tool.contains("sed") || tool.contains("perl") {
            return words.last().is_none_or(|file| outside(file));
        }
        !temp || words.iter().any(|w| !w.starts_with('\'') && outside(w))
    };
    WRITES.find_iter(part).any(changes)
        || MOVES.captures_iter(part).any(|c| {
            let words = arguments(&c[2]);
            // A copy changes only its target: a backup in a temp place leaves the project as it is.
            let copy = c[1].eq_ignore_ascii_case("cp");
            words.iter().skip(if copy { words.len().saturating_sub(1) } else { 0 }).any(|w| outside(w))
        })
        || TEE.captures_iter(part).any(|c| outside(&c[2]))
        || REDIRECT.captures_iter(part).any(|c| !c[1].starts_with('&') && outside(&c[1]))
}

/// A Bash command that changes files of the project, as far as the command line tells. A new
/// folder alone changes none.
pub fn bash_writes(command: &str) -> bool {
    let bare = bare(command);
    let known = variables(&bare);
    let bare = filled(&bare, &known);
    let parts = parts(&bare);
    let runs: Vec<bool> = parts.iter().filter(|(_, part)| SCRIPT.is_match(part)).map(|(temp, _)| *temp).collect();
    let temp = if runs.is_empty() { parts.last().is_some_and(|(temp, _)| *temp) } else { runs.iter().all(|t| *t) };
    parts.iter().any(|(temp, part)| part_writes(part, *temp)) || script_writes(&filled(command, &known), temp)
}

/// Inline python, node or PowerShell code that writes files, unless every path it names is a
/// temp place. Heredoc bodies count here: they are the code.
fn script_writes(command: &str, temp: bool) -> bool {
    let code = OWN.replace_all(command, "\n");
    let writes = SCRIPT_WRITES.is_match(&code) || (POWERSHELL_WRITES.is_match(&code) && POWERSHELL.is_match(&code));
    if !writes || !SCRIPT.is_match(&code) {
        return false;
    }
    let paths: Vec<&str> = [&*DOUBLE, &*SINGLE]
        .into_iter()
        .flat_map(|quote| quote.captures_iter(&code).filter_map(|c| c.get(1)).map(|m| m.as_str()))
        .filter(|text| PATHISH.is_match(text))
        .collect();
    if paths.is_empty() { !temp } else { paths.iter().any(|path| !aside(path) && !(temp && below(path))) }
}

/// A Bash command that only reads: search, list, show, log or a wisply lookup.
pub fn looks(command: &str) -> bool {
    LOOKS.is_match(command)
}

/// A Bash command that tests, builds or checks the work, or runs a check the user named.
pub fn checks(command: &str, named: &[&str]) -> bool {
    CHECKS.is_match(command) || named.iter().any(|said| runs(command, said))
}

/// The command runs the named check: all of it, or one of its commands of two words or more, word
/// for word ("grep -c preorder index.html prints 1 or more").
fn runs(command: &str, said: &str) -> bool {
    let said = flat(said.trim().trim_matches(|c| c == '`' || c == '"' || c == '\''));
    if said.chars().count() < CHECK_CHARS {
        return false;
    }
    flat(command).contains(&said)
        || command.split(['\n', ';', '|', '&']).map(flat).any(|part| {
            part.contains(' ')
                && part.chars().count() >= CHECK_CHARS
                && !part.starts_with("cd ")
                && said.contains(&part)
        })
}

/// Lower case with single spaces.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The part of a typed task after its first check word ("... Check: npm test passes"), so a command
/// named there counts as the check.
pub fn check_in(task: &str) -> &str {
    CHECK_SAID.find(task).map_or("", |m| &task[m.end()..])
}

/// The goal and check of `wisply pyramid ok "<goal> | <check>"` in a Bash command.
pub fn agreed_in(command: &str) -> Option<(String, String)> {
    let rest = AGREED.captures(command)?.get(1)?.as_str().trim();
    let said = match rest.chars().next()? {
        q @ ('"' | '\'') => rest[1..].split(q).next().unwrap_or_default(),
        _ => rest.split([';', '&']).next().unwrap_or_default(),
    };
    let mut parts = said.splitn(3, '|').map(str::trim);
    let goal = parts.next().unwrap_or_default();
    let check = parts.next().unwrap_or_default();
    (!goal.is_empty() && !goal.starts_with("--")).then(|| (goal.to_string(), check.to_string()))
}

/// AskUserQuestion came back with the user's answers.
pub fn answered(response: &Value) -> bool {
    match &response["answers"] {
        Value::Object(all) => all.values().any(|v| v.as_str().is_none_or(|s| !s.trim().is_empty())),
        Value::Array(all) => !all.is_empty(),
        Value::String(s) => !s.trim().is_empty(),
        _ => response.as_str().is_some_and(|s| s.to_lowercase().contains("answer")),
    }
}
