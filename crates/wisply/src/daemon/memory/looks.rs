//! The designs of the graph in the window: built-in ones, and the user's own in `graph.json`, which stays on this PC.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail};

use super::super::Daemon;

const FILE: &str = "graph.json";
const OWN_MAX: usize = 50;
const NAME_MAX: usize = 40;
const COLORS_MAX: usize = 12;
const LOOKS: &[&str] = &["hole", "galaxy", "plain"];
const USAGE: &str = "wisply graph | graph use <name> | graph show <name> | graph new <name> [from=<design>] [key=value ...] | \
                     graph set <name> key=value ... | graph rename <old> <new> | graph delete <name>";
const KEYS: &str = "look=hole|galaxy|plain colors=#rrggbb,#rrggbb,... accent=#rrggbb background=#rrggbb size=0.5-2 glow=0-2 \
                    motion=0-3 dust=0-3 (an empty colour is the look's own)";
/// Numbers of a design with the least and the most they may be; 1 is how the look was made.
const NUMBERS: &[(&str, f64, f64)] =
    &[("size", 0.5, 2.0), ("glow", 0.0, 2.0), ("motion", 0.0, 3.0), ("dust", 0.0, 3.0)];

type Design = Map<String, Value>;

fn design(name: &str, look: &str, colors: &[&str], accent: &str, background: &str) -> Design {
    let mut out = Design::new();
    out.insert("name".into(), json!(name));
    out.insert("look".into(), json!(look));
    out.insert("colors".into(), json!(colors));
    out.insert("accent".into(), json!(accent));
    out.insert("background".into(), json!(background));
    for (key, _, _) in NUMBERS {
        out.insert((*key).into(), json!(1.0));
    }
    out
}

fn presets() -> Vec<Design> {
    vec![
        design("Black hole", "hole", &[], "", ""),
        design("Galaxy", "galaxy", &[], "", ""),
        design("Plain", "plain", &[], "", ""),
        design("Blue hole", "hole", &["#7cc7ff", "#4d7dff", "#b7e3ff", "#5ff2ff", "#a99bff"], "#3f8cff", "#02050d"),
        design(
            "Ember",
            "galaxy",
            &["#ff7a1f", "#ffe014", "#ff3b2e", "#ffb347", "#ff2e6e", "#ffd9a0", "#d9480f"],
            "#ff6a1a",
            "#120806",
        ),
        design(
            "Aurora",
            "galaxy",
            &["#2dff8a", "#19e3ff", "#9dff3d", "#4d7dff", "#5fffd0", "#a066ff", "#d6fff0"],
            "#1fe0a0",
            "#04110f",
        ),
    ]
}

fn named<'a>(list: &'a [Design], name: &str) -> Option<&'a Design> {
    let want = name.trim().to_lowercase();
    list.iter().find(|d| title(d).to_lowercase() == want)
}

fn title(d: &Design) -> &str {
    d.get("name").and_then(Value::as_str).unwrap_or("")
}

fn name_of(words: &str) -> Result<String, Fail> {
    let name = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let fits = |c: char| c.is_alphanumeric() || " -_.".contains(c);
    if name.is_empty() {
        return Err(Fail::hint("the design needs a name", USAGE));
    }
    if name.chars().count() > NAME_MAX || !name.chars().all(fits) || !name.starts_with(char::is_alphanumeric) {
        return Err(Fail::new(format!(
            "a name starts with a letter or digit and has up to {NAME_MAX} of them, spaces, - _ ."
        )));
    }
    Ok(name)
}

fn color(text: &str) -> Result<String, Fail> {
    let hex = text.trim().trim_start_matches('#').to_lowercase();
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) || ![3, 6].contains(&hex.len()) {
        return Err(Fail::hint(format!("'{text}' is no colour"), "#ff7a1f"));
    }
    Ok(if hex.len() == 3 {
        format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>())
    } else {
        format!("#{hex}")
    })
}

fn put(d: &mut Design, key: &str, value: &str) -> Result<(), Fail> {
    let set = match key {
        "look" if LOOKS.contains(&value) => json!(value),
        "look" => return Err(Fail::hint(format!("unknown look '{value}'"), LOOKS.join(", "))),
        "colors" => {
            let all = value.split(',').filter(|c| !c.trim().is_empty()).map(color).collect::<Result<Vec<_>, _>>()?;
            if all.len() > COLORS_MAX {
                return Err(Fail::new(format!("{} colours, at most {COLORS_MAX}", all.len())));
            }
            json!(all)
        }
        "accent" | "background" if value.trim().is_empty() => json!(""),
        "accent" | "background" => json!(color(value)?),
        _ => {
            let Some((_, low, high)) = NUMBERS.iter().find(|(name, _, _)| *name == key) else {
                return Err(Fail::hint(format!("a design has no '{key}'"), KEYS));
            };
            let number = value.trim().parse::<f64>().ok().filter(|n| (*low..=*high).contains(n));
            json!(number.ok_or_else(|| Fail::new(format!("{key} is a number from {low} to {high}, not '{value}'")))?)
        }
    };
    d.insert(key.into(), set);
    Ok(())
}

/// One saved design with every key checked again: the file can be edited by hand.
fn checked(raw: &Value) -> Option<Design> {
    let raw = raw.as_object()?;
    let mut out = design(&name_of(title(raw)).ok()?, "galaxy", &[], "", "");
    for (key, value) in raw.iter().filter(|(key, _)| *key != "name") {
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Array(all) => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
            other => other.to_string(),
        };
        let _ = put(&mut out, key, &text);
    }
    Some(out)
}

#[derive(Default)]
struct Looks {
    /// Empty: nothing chosen yet, so the window takes the look that fits its theme.
    active: String,
    own: Vec<Design>,
}

impl Looks {
    fn load(home: &Path) -> Result<Looks, Fail> {
        let path = home.join(FILE);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Looks::default()),
            Err(e) => return Err(Fail::new(format!("cannot read {} ({e})", path.display()))),
        };
        let saved: Value = serde_json::from_str(&text)
            .map_err(|e| Fail::new(format!("{} is not valid JSON ({e}); fix or delete it", path.display())))?;
        let own = saved["designs"].as_array().map(|all| all.iter().filter_map(checked).collect()).unwrap_or_default();
        Ok(Looks { active: saved["active"].as_str().unwrap_or("").to_string(), own })
    }

    fn save(&self, home: &Path) -> Result<(), Fail> {
        let text = serde_json::to_string_pretty(&json!({"active": self.active, "designs": self.own}))
            .map_err(|e| Fail::new(e.to_string()))?;
        let path = home.join(FILE);
        wisply_core::save(&path, text).map_err(|e| Fail::new(format!("cannot save {} ({e})", path.display())))
    }

    fn all(&self) -> Vec<Design> {
        presets().into_iter().chain(self.own.iter().cloned()).collect()
    }

    fn find(&self, name: &str) -> Result<Design, Fail> {
        let all = self.all();
        named(&all, name).cloned().ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(title).collect();
            Fail::hint(format!("no design '{}'", name.trim()), format!("one of: {}", names.join(", ")))
        })
    }

    fn mine(&mut self, name: &str) -> Result<&mut Design, Fail> {
        let title_of = title(&self.find(name)?).to_string();
        self.own.iter_mut().find(|d| title(d) == title_of).ok_or_else(|| {
            Fail::hint(
                format!("'{title_of}' is built in and stays as it is"),
                format!("wisply graph new \"My {title_of}\" from=\"{title_of}\" ..."),
            )
        })
    }

    fn free(&self, name: &str) -> Result<(), Fail> {
        match named(&self.all(), name) {
            Some(d) => Err(Fail::new(format!("there already is a design '{}'", title(d)))),
            None => Ok(()),
        }
    }
}

fn line(d: &Design) -> String {
    let text = |key: &str| d.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let colors: Vec<&str> =
        d["colors"].as_array().map(|c| c.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let mut out = format!("look={}", text("look"));
    if !colors.is_empty() {
        out += &format!(" colors={}", colors.join(","));
    }
    for key in ["accent", "background"].into_iter().filter(|key| !text(key).is_empty()) {
        out += &format!(" {key}={}", text(key));
    }
    for (key, _, _) in NUMBERS {
        out += &format!(" {key}={}", d[*key]);
    }
    out
}

/// The words before the first `key=value`, and the pairs after them.
fn split(words: &[String]) -> Result<(String, Vec<(String, String)>), Fail> {
    let at = words.iter().position(|w| w.contains('=')).unwrap_or(words.len());
    let pairs = words[at..]
        .iter()
        .map(|w| {
            let (key, value) = w.split_once('=').ok_or_else(|| Fail::hint(format!("'{w}' is no key=value"), KEYS))?;
            Ok((key.trim().to_lowercase(), value.to_string()))
        })
        .collect::<Result<_, Fail>>()?;
    Ok((words[..at].join(" "), pairs))
}

fn change(home: &Path, words: &[String]) -> Result<String, Fail> {
    let mut looks = Looks::load(home)?;
    let what = words.first().map_or("list", String::as_str);
    let (name, pairs) = split(words.get(1..).unwrap_or_default())?;
    if !pairs.is_empty() && !matches!(what, "new" | "set") {
        return Err(Fail::hint(format!("graph {what} takes no key=value"), USAGE));
    }
    let said = match what {
        "list" => {
            let rows: Vec<String> = looks
                .all()
                .iter()
                .enumerate()
                .map(|(i, d)| {
                    let mark = if title(d) == looks.active { "* " } else { "  " };
                    let own = if i < presets().len() { "built in" } else { "yours" };
                    format!("{mark}{} ({own}) {}", title(d), line(d))
                })
                .collect();
            let none = if looks.active.is_empty() { "\nnone chosen: black hole, plain in the light theme" } else { "" };
            return Ok(format!("{}{none}\n{USAGE}\nkeys: {KEYS}", rows.join("\n")));
        }
        "show" => {
            let d = looks.find(&name)?;
            return Ok(format!("{}: {}", title(&d), line(&d)));
        }
        "use" => {
            looks.active = title(&looks.find(&name)?).to_string();
            format!("the graph now shows '{}'", looks.active)
        }
        "new" => {
            let name = name_of(&name)?;
            looks.free(&name)?;
            if looks.own.len() >= OWN_MAX {
                return Err(Fail::hint(format!("{OWN_MAX} own designs already"), "wisply graph delete <name>"));
            }
            let from = pairs.iter().find(|(key, _)| key == "from").map_or("Galaxy", |(_, value)| value);
            let mut d = looks.find(from)?;
            d.insert("name".into(), json!(name));
            for (key, value) in pairs.iter().filter(|(key, _)| key != "from") {
                put(&mut d, key, value)?;
            }
            let said = format!("made '{name}' and shows it in the graph: {}", line(&d));
            looks.own.push(d);
            looks.active = name;
            said
        }
        "set" => {
            if pairs.is_empty() {
                return Err(Fail::hint("set what?", KEYS));
            }
            let d = looks.mine(&name)?;
            for (key, value) in &pairs {
                put(d, key, value)?;
            }
            format!("changed '{}': {}", title(d), line(d))
        }
        "rename" => {
            let [_, old, new] = words else { return Err(Fail::hint("which name, and what new one?", USAGE)) };
            let new = name_of(new)?;
            if old.trim().to_lowercase() != new.to_lowercase() {
                looks.free(&new)?;
            }
            let d = looks.mine(old)?;
            let was = title(d).to_string();
            d.insert("name".into(), json!(new));
            if looks.active == was {
                looks.active.clone_from(&new);
            }
            format!("'{was}' is now '{new}'")
        }
        "delete" => {
            let gone = title(looks.mine(&name)?).to_string();
            let look = looks.find(&gone)?["look"].as_str().unwrap_or("").to_string();
            looks.own.retain(|d| title(d) != gone);
            if looks.active == gone {
                looks.active = presets().iter().find(|d| d["look"] == look.as_str()).map_or("", title).to_string();
            }
            format!("deleted '{gone}'")
        }
        _ => return Err(Fail::hint(format!("unknown: graph {what}"), USAGE)),
    };
    looks.save(home)?;
    Ok(said)
}

pub fn run(d: &Daemon, c: &Call) -> Result<String, Fail> {
    change(&d.home, &c.pos)
}

/// What the window draws and offers. A broken file leaves the built-in designs and says so.
pub fn board(d: &Daemon) -> Value {
    let (looks, problem) = match Looks::load(&d.home) {
        Ok(looks) => (looks, String::new()),
        Err(e) => (Looks::default(), e.text()),
    };
    let built_in = presets().len();
    let designs: Vec<Value> = looks
        .all()
        .into_iter()
        .enumerate()
        .map(|(i, mut d)| {
            d.insert("own".into(), json!(i >= built_in));
            Value::Object(d)
        })
        .collect();
    json!({"active": looks.active, "designs": designs, "problem": problem})
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(std::path::PathBuf);

    impl Home {
        fn new(tag: &str) -> Home {
            let dir = std::env::temp_dir().join(format!("wisply-looks-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Home(dir)
        }

        fn run(&self, words: &[&str]) -> Result<String, String> {
            change(&self.0, &words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>()).map_err(|e| e.text())
        }

        fn active(&self) -> String {
            Looks::load(&self.0).unwrap().active
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_design_is_kept_shown_and_can_be_changed_renamed_and_deleted() {
        let h = Home::new("life");
        assert_eq!(h.active(), "");
        assert!(h.run(&["use", "galaxy"]).unwrap().contains("'Galaxy'"));
        let made = h.run(&["new", "Lava", "flow", "from=Ember", "colors=#F00,ff9900", "glow=1.5"]).unwrap();
        assert!(made.contains("look=galaxy colors=#ff0000,#ff9900 accent=#ff6a1a"), "{made}");
        assert_eq!(h.active(), "Lava flow");
        assert!(h.run(&["set", "lava flow", "look=hole", "accent=", "motion=0"]).unwrap().contains("look=hole"));
        let shown = h.run(&["show", "Lava flow"]).unwrap();
        assert!(!shown.contains("accent") && shown.contains("motion=0") && shown.contains("glow=1.5"), "{shown}");
        h.run(&["rename", "Lava flow", "LAVA FLOW"]).unwrap();
        assert_eq!(h.active(), "LAVA FLOW");
        h.run(&["delete", "lava flow"]).unwrap();
        assert_eq!(h.active(), "Black hole");
        assert!(h.run(&["show", "lava flow"]).is_err());
    }

    #[test]
    fn bad_input_changes_nothing() {
        let h = Home::new("bad");
        h.run(&["new", "Mine"]).unwrap();
        for words in [
            &["new", "mine"][..],
            &["new", "Galaxy"],
            &["new", ""],
            &["new", "a/b"],
            &["new", "X", "look=cube"],
            &["new", "X", "colors=red"],
            &["new", "X", "from=nothing"],
            &["set", "Mine", "glow=9"],
            &["set", "Mine", "glow=NaN"],
            &["set", "Mine", "speed=1"],
            &["set", "Mine"],
            &["set", "Galaxy", "glow=1"],
            &["delete", "Galaxy"],
            &["rename", "Mine", "Plain"],
            &["use", "Mine", "glow=1"],
            &["fly"],
        ] {
            assert!(h.run(words).is_err(), "{words:?}");
        }
        let looks = Looks::load(&h.0).unwrap();
        assert_eq!((looks.own.len(), looks.active.as_str()), (1, "Mine"));
        assert_eq!(looks.own[0], design("Mine", "galaxy", &[], "", ""));
    }

    #[test]
    fn a_broken_file_is_named_and_never_overwritten() {
        let h = Home::new("broken");
        fs::write(h.0.join(FILE), "{oops").unwrap();
        assert!(h.run(&["use", "Galaxy"]).unwrap_err().contains("not valid JSON"));
        assert_eq!(fs::read_to_string(h.0.join(FILE)).unwrap(), "{oops");
        let odd = json!({"active": "A", "designs": [{"name": "A", "look": "cube", "glow": 99, "size": 1.5}, 7, {"look": "hole"}]});
        fs::write(h.0.join(FILE), odd.to_string()).unwrap();
        let looks = Looks::load(&h.0).unwrap();
        assert_eq!(looks.own.len(), 1);
        assert_eq!(
            (&looks.own[0]["look"], &looks.own[0]["glow"], &looks.own[0]["size"]),
            (&json!("galaxy"), &json!(1.0), &json!(1.5))
        );
    }

    #[test]
    fn every_built_in_design_passes_its_own_check() {
        for d in presets() {
            assert_eq!(checked(&Value::Object(d.clone())), Some(d));
        }
    }
}
