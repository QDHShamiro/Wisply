//! Every model that was built stays as text in `~/.wisply/forge/models` (`NAME.forge` and a small
//! `NAME.info`), so that it can be found again and placed with `use "NAME"`. A newer version takes
//! the name; the one before moves to `models/old`. Nothing in there is ever deleted.

use crate::diag::nearest;
use crate::pipeline::BuildResult;
use crate::store::{Key, off, root, write_whole};
use std::path::{Path, PathBuf};

const MAX_TEXT: u64 = 1 << 20;
const MAX_MODELS: usize = 5000;
const SHOWN: usize = 20;

/// A model of the library.
pub struct Kept {
    pub name: String,
    pub text: String,
    /// its own file
    pub path: PathBuf,
    /// where it was built: the paths in the text are relative to this file
    pub source: PathBuf,
    /// `0.45x0.9x0.45`, empty if unknown
    pub size: String,
    pub tris: String,
}

/// `~/.wisply/forge/lib`: files somebody put there by hand (`use "lib:NAME"`).
pub fn lib_dir() -> Option<PathBuf> {
    root().map(|r| r.join("lib"))
}

fn models_dir() -> Option<PathBuf> {
    root().filter(|_| !off()).map(|r| r.join("models"))
}

/// A model name as a file name; None if nothing usable is left.
fn file_name(name: &str) -> Option<String> {
    let s: String =
        name.trim().chars().take(64).map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let s = s.to_lowercase();
    if s.chars().all(|c| c == '_') || matches!(s.as_str(), "stdin" | "model") {
        return None;
    }
    // names Windows keeps for devices
    let device = matches!(s.as_str(), "con" | "prn" | "aux" | "nul")
        || (s.len() == 4 && (s.starts_with("com") || s.starts_with("lpt")) && s.as_bytes()[3].is_ascii_digit());
    Some(if device { format!("{s}_") } else { s })
}

fn text_of(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    if !m.is_file() || m.len() > MAX_TEXT { None } else { std::fs::read_to_string(p).ok() }
}

fn read(path: PathBuf) -> Option<Kept> {
    let text = text_of(&path)?;
    let info = text_of(&path.with_extension("info")).unwrap_or_default();
    let field = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')).unwrap_or("").trim();
    let source = if field("source").is_empty() { path.clone() } else { PathBuf::from(field("source")) };
    Some(Kept {
        name: path.file_stem()?.to_str()?.to_string(),
        size: field("size").to_string(),
        tris: field("tris").to_string(),
        text,
        source,
        path,
    })
}

/// The model built under this name.
pub fn model(name: &str) -> Option<Kept> {
    read(models_dir()?.join(format!("{}.forge", file_name(name)?)))
}

/// Everything in the library, by name.
fn all() -> Vec<Kept> {
    let mut files: Vec<PathBuf> = [models_dir(), lib_dir()]
        .into_iter()
        .flatten()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "forge"))
        .take(MAX_MODELS)
        .collect();
    files.sort();
    files.into_iter().filter_map(read).collect()
}

/// The closest name for one that is not there (also in the other language).
pub fn suggest(name: &str) -> Option<String> {
    let all = all();
    if let Some((_, k)) = search(&all, name).first() {
        return Some(k.name.clone());
    }
    nearest(&name.to_lowercase(), all.iter().map(|k| k.name.as_str())).map(str::to_string)
}

// ---------------------------------------------------------------- keep

/// Keep the source of a good build.
pub fn keep(file: &str, text: &str, r: &BuildResult) {
    if r.ok && !r.checked_only && text.len() as u64 <= MAX_TEXT {
        let _ = keep_in(file, text, r);
    }
}

fn keep_in(file: &str, text: &str, r: &BuildResult) -> Option<()> {
    let (dir, name) = (models_dir()?, file_name(&r.name)?);
    let source = std::path::absolute(file).ok()?;
    // a file of the library itself, or a model on top of its own older version
    if source.starts_with(std::path::absolute(root()?).ok()?) || reaches(text, &name, 0) {
        return None;
    }
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{name}.forge"));
    let old = std::fs::read(&path).ok();
    if old.as_deref() != Some(text.as_bytes()) {
        if let Some(old) = old {
            let mut k = Key::new("model", "");
            k.bytes(&old);
            let past = dir.join("old");
            std::fs::create_dir_all(&past).ok()?;
            write_whole(&past.join(format!("{name}-{}.forge", &k.hex()[..8])), &old).ok()?;
        }
        write_whole(&path, text.as_bytes()).ok()?;
    }
    let [w, h, d] = r.size.map(|v| crate::lang::fmt_num((v * 1000.0).round() / 1000.0));
    let info = format!("source {}\nsize {w}x{h}x{d}\ntris {}\n", source.display(), r.tris);
    let p = path.with_extension("info");
    if std::fs::read(&p).ok().as_deref() != Some(info.as_bytes()) {
        write_whole(&p, info.as_bytes()).ok()?;
    }
    Some(())
}

/// Does this source place the model `name`, itself or through other models of the library?
fn reaches(text: &str, name: &str, depth: u32) -> bool {
    text.lines().filter_map(used_name).any(|u| {
        file_name(&u)
            .is_some_and(|u| u == name || (depth < 4 && model(&u).is_some_and(|m| reaches(&m.text, name, depth + 1))))
    })
}

/// `use "chair" ...` -> chair
fn used_name(line: &str) -> Option<String> {
    let mut w = line.split_whitespace();
    if !w.next()?.eq_ignore_ascii_case("use") {
        return None;
    }
    let s = line.trim_start().get(3..)?.trim_start();
    let n = match s.strip_prefix('"') {
        Some(q) => q.split('"').next()?,
        None => s.split_whitespace().next()?,
    };
    Some(n.trim_end_matches(".forge").to_string())
}

// ---------------------------------------------------------------- find

/// Words that mean the same thing, one group per line (plurals only where they change the stem).
const WORDS: &str = "\
chair stuhl stuehle hocker stool
sofa couch sessel armchair
table tisch desk schreibtisch
bed bett
shelf regal bookcase shelves
cupboard schrank wardrobe cabinet closet kommode dresser drawer schublade
lamp lampe light leuchte licht lantern laterne
door tuer tor gate
window fenster
house haus haeuser building gebaeude hut huette cottage
tower turm tuerme castle burg schloss
wall wand waende mauer fence zaun
roof dach
stairs treppe steps ladder leiter
bridge bruecke
street strasse road weg path
tree baum baeume
plant pflanze flower blume bush busch
mushroom pilz
rock stein stone fels boulder
mountain berg hill huegel
water wasser waterfall wasserfall river fluss fountain brunnen well
car auto vehicle fahrzeug truck lkw bus
wheel rad raeder tire reifen
bike fahrrad bicycle motorcycle motorrad
train zug zuege locomotive lokomotive
ship schiff boat boot
plane flugzeug airplane aircraft rocket rakete helicopter hubschrauber
person mensch human mann frau man woman figur character
animal tier creature wesen
dog hund
cat katze
horse pferd
dragon drache
bird vogel voegel
fish fisch
dino dinosaur dinosaurier trex raptor
monster zombie ghost geist
robot roboter
sword schwert schwerter dagger dolch knife messer blade klinge
axe axt aexte hammer
shield schild
gun waffe weapon pistol pistole rifle gewehr
bow bogen arrow pfeil
helmet helm armor ruestung
crown krone ring jewel schmuck
chest truhe crate kiste box schachtel
barrel fass faesser tonne
bucket eimer
bottle flasche
cup tasse mug becher glass glas
plate teller bowl schuessel schale
pot topf toepfe pan pfanne
fork gabel spoon loeffel
bread brot cake kuchen pizza food essen
apple apfel aepfel fruit obst frucht
key schluessel lock schloss
book buch buecher
clock uhr watch
picture bild frame rahmen mirror spiegel
sign schild tafel board
screen bildschirm monitor tv fernseher
phone telefon handy
computer rechner laptop
fridge kuehlschrank
oven ofen stove herd fireplace kamin
sink waschbecken bathtub badewanne toilet toilette
register kasse
extinguisher feuerloescher
tool werkzeug
gear zahnrad
pipe rohr tube
screw schraube bolt nut mutter
candle kerze torch fackel fire feuer
coin muenze gold money geld
gift geschenk present
ball kugel sphere
toy spielzeug doll puppe
head kopf koepfe face gesicht
red rot
blue blau
green gruen
yellow gelb
black schwarz
white weiss
wood wooden holz hoelzern oak eiche walnut nussbaum pine kiefer birch birke plywood sperrholz
leather leder
fabric stoff cloth
metal metall steel stahl iron eisen
old alt
big gross large
small klein
";

/// Words every source is full of: `box` is a shape here, not a chest.
const LANGUAGE: &[&str] = &[
    "box", "sphere", "ball", "cone", "tube", "ring", "plane", "torus", "poly", "rect", "text", "part", "model", "use",
];

/// Lower case without umlauts: `Stühle`, `stuehle` and `stuhle` are one word.
fn fold(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => o.push('a'),
            'ö' => o.push('o'),
            'ü' => o.push('u'),
            'ß' => o.push_str("ss"),
            c => o.push(c),
        }
    }
    o.replace("ae", "a").replace("oe", "o").replace("ue", "u")
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// How well one word of a model answers one asked word: whole, a part of it, not at all.
fn hit(have: &str, ask: &str) -> u32 {
    let plural = |e: &str| matches!(e, "s" | "es" | "e" | "en" | "n" | "er" | "r");
    if have == ask {
        3
    } else if ask.len() >= 4 && have.contains(ask)
        || ask.len() == 3 && have.ends_with(ask)
        || have.len() >= 4 && ask.strip_prefix(have).is_some_and(plural)
    {
        2
    } else {
        0
    }
}

/// Models that answer every asked word, the best first. When there is none, those that answer most of the words
/// with their name or a part.
fn search<'a>(all: &'a [Kept], ask: &str) -> Vec<(u32, &'a Kept)> {
    let groups: Vec<Vec<String>> = WORDS.lines().map(|l| words(l).map(fold).collect()).collect();
    let asked: Vec<(String, Vec<&str>)> = words(&fold(ask))
        .map(|w| {
            let same = groups.iter().filter(|g| g.iter().any(|x| x == w));
            (w.to_string(), same.flatten().map(String::as_str).collect())
        })
        .collect();
    // (words answered, how well, model)
    let mut out: Vec<(usize, u32, &Kept)> = Vec::new();
    for k in all {
        let name = fold(&k.name);
        let parts = fold(&part_names(&k.text).join(" "));
        let text = fold(&k.text);
        let score = |w: &str| {
            let best = |s: &str| words(s).map(|h| hit(h, w)).max().unwrap_or(0);
            (best(&name) * 100)
                .max(best(&parts) * 10)
                .max(u32::from(!LANGUAGE.contains(&w) && words(&text).any(|h| h == w)))
        };
        let each = asked.iter().map(|(w, same)| {
            let other = same.iter().filter(|s| *s != w).map(|s| score(s)).max().unwrap_or(0);
            (score(w) * 2).max(other)
        });
        let each: Vec<u32> = each.collect();
        let n = each.iter().filter(|s| **s > 0).count();
        if n == each.len() || each.iter().any(|s| *s >= 10) {
            out.push((n, each.iter().sum(), k));
        }
    }
    let most = out.iter().map(|o| o.0).max().unwrap_or(0);
    out.retain(|o| o.0 == most);
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.name.cmp(&b.2.name)));
    out.into_iter().map(|o| (o.1, o.2)).collect()
}

fn part_names(text: &str) -> Vec<&str> {
    let mut v = Vec::new();
    for l in text.lines() {
        let mut w = l.split_whitespace();
        if w.next() == Some("part")
            && let Some(n) = w.next().map(|n| n.trim_matches('"'))
            && !v.contains(&n)
        {
            v.push(n);
        }
    }
    v
}

/// `find WORDS`: one line per model; `png` makes a preview of each and names it.
pub fn find(ask: &str, png: bool) -> (String, bool) {
    let all = all();
    let hits = search(&all, ask);
    if hits.is_empty() {
        return (format!("no model for '{ask}' ({} kept)\n", all.len()), false);
    }
    let mut out = String::new();
    for (_, k) in hits.iter().take(SHOWN) {
        let names = part_names(&k.text);
        let more = if names.len() > 8 { format!(" +{}", names.len() - 8) } else { String::new() };
        let shown = names[..names.len().min(8)].join(" ");
        out += &format!("{} {} tris={} parts: {shown}{more}", k.name, or_dash(&k.size), or_dash(&k.tris));
        if png && let Some(p) = preview(k) {
            out += &format!(" png: {}", p.display());
        }
        out.push('\n');
    }
    if hits.len() > SHOWN {
        out += &format!("+{} more, add a word\n", hits.len() - SHOWN);
    }
    (out, true)
}

fn or_dash(s: &str) -> &str {
    if s.is_empty() { "-" } else { s }
}

/// The preview next to the kept source, rendered when it is missing or older.
fn preview(k: &Kept) -> Option<PathBuf> {
    let p = k.path.with_extension("png");
    let time = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if time(&p).is_none_or(|t| time(&k.path).is_some_and(|s| s > t)) {
        let opts = crate::BuildOpts { png: Some(p.clone()), ..Default::default() };
        if !crate::build(k.source.to_str()?, &k.text, &opts).ok {
            return None;
        }
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(name: &str, text: &str) -> Kept {
        Kept {
            name: name.into(),
            text: text.into(),
            path: PathBuf::new(),
            source: PathBuf::new(),
            size: String::new(),
            tris: String::new(),
        }
    }

    #[test]
    fn a_word_no_model_knows_does_not_hide_the_others() {
        let all =
            [kept("chair", "part seat mat=plywood\n  box 1 1 1\n"), kept("table", "part top mat=steel\n  box 1 1 1\n")];
        let names = |ask: &str| search(&all, ask).iter().map(|h| h.1.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("wooden chair"), ["chair"]);
        assert_eq!(names("ein schoener Stuhl"), ["chair"]);
        assert_eq!(names("steel"), ["table"]);
        assert!(names("purple elephant").is_empty());
    }

    #[test]
    fn a_model_is_found_in_both_languages() {
        let all = [
            kept("garden_chair", "part seat mat=oak\n  box 1 1 1\n"),
            kept("kitchen", "# a table and a chair\npart table\n  box 1 1 1\n"),
            kept("fridge", "part door\n  box 1 1 1\n"),
        ];
        let names = |q: &str| search(&all, q).iter().map(|h| h.1.name.as_str()).collect::<Vec<_>>();
        for q in ["chair", "stuhl", "Stuhl", "Stühle", "stuehle"] {
            assert_eq!(names(q), ["garden_chair", "kitchen"], "{q}");
        }
        assert_eq!(names("Tisch"), ["kitchen"]);
        assert_eq!(names("Tür"), ["fridge"]);
        assert_eq!(names("kühlschrank"), ["fridge"]);
        assert_eq!(names("garden stuhl"), ["garden_chair"]);
        assert_eq!(names("eiche"), ["garden_chair"], "words of the source count too");
        assert!(names("rocket").is_empty());
        assert!(names("Truhe").is_empty(), "the shape word box is no chest");
        assert_eq!(names("fridges"), ["fridge"]);
        assert_eq!(names("").len(), 3, "no words: everything");
    }

    #[test]
    fn names_become_safe_file_names() {
        assert_eq!(file_name("Big Chair").as_deref(), Some("big_chair"));
        assert_eq!(file_name("../../x").as_deref(), Some("______x"));
        assert_eq!(file_name("Stühle").as_deref(), Some("stühle"));
        assert_eq!(file_name("NUL").as_deref(), Some("nul_"));
        assert_eq!(file_name("com1").as_deref(), Some("com1_"));
        assert_eq!(file_name("stdin"), None);
        assert_eq!(file_name(" .. "), None);
        assert!(file_name(&"x".repeat(500)).unwrap().len() <= 64);
    }

    #[test]
    fn the_used_name_is_read_from_the_line() {
        assert_eq!(used_name("  use \"big chair\" at 1 0 0").as_deref(), Some("big chair"));
        assert_eq!(used_name("use chair at 1 0 0").as_deref(), Some("chair"));
        assert_eq!(used_name("USE \"chair.forge\"").as_deref(), Some("chair"));
        assert_eq!(used_name("used x"), None);
        assert_eq!(used_name("use"), None);
    }
}
