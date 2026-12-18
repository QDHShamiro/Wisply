use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

use roxmltree::{Document, Node};

use super::super::secure::zip::Zip;
use super::files::{self, Ignore, Kind};
use super::report::{Hit, Meta, Sev};
use super::rules::{DOC, SHEET, SLIDE, words};
use super::scan::{Source, rule_hits};
use super::text;

const PART_LIMIT: u64 = 40_000_000;
const PDF_LIMIT: u64 = 80_000_000;
const PDF_PAGES: usize = 400;
const LIBS: &[&str] = &[
    "python-docx",
    "python-pptx",
    "openpyxl",
    "xlsxwriter",
    "docx4j",
    "phpword",
    "phpoffice",
    "phpspreadsheet",
    "phppresentation",
    "pptxgenjs",
    "exceljs",
    "sheetjs",
    "aspose",
    "apache poi",
    "officegen",
    "un-named",
    "reportlab",
    "fpdf",
    "jspdf",
    "pdfkit",
    "pdf-lib",
    "tcpdf",
    "dompdf",
    "mpdf",
    "pdfmake",
    "pypdf",
    "docxtemplater",
    "html-docx",
];
const AI_TOOLS: &[&str] = &[
    "chatgpt",
    "openai",
    "claude",
    "anthropic",
    "gemini",
    "copilot",
    "gamma.app",
    "gamma ",
    "tome",
    "beautiful.ai",
    "jasper",
    "notebooklm",
    "perplexity",
    "manus",
    "genspark",
    "kimi",
    "deepseek",
];
const DEFAULT_TITLES: &[&str] = &[
    "word document",
    "powerpoint presentation",
    "pptxgenjs presentation",
    "untitled",
    "untitled document",
    "untitled presentation",
    "unbenannt",
    "presentation",
    "präsentation",
    "document",
    "dokument",
    "title",
];
const DEFAULT_SHEETS: &[&str] = &["sheet", "tabelle", "feuil", "hoja", "foglio", "blad", "arkusz", "planilha"];
const TOTALS: &[&str] = &[
    "total",
    "totals",
    "sum",
    "summe",
    "gesamt",
    "gesamtsumme",
    "subtotal",
    "zwischensumme",
    "average",
    "durchschnitt",
    "mittelwert",
    "grand total",
];

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "docs.made-by-library",
        sev: Sev::Low,
        why: "file properties show it was built by a code library",
        fix: "set title and author, or open and save it once in Word, PowerPoint, Excel or LibreOffice",
    },
    Meta {
        id: "docs.python-docx-template",
        sev: Sev::Low,
        why: "built on python-docx's default template (2013, US Letter, old blue headings)",
        fix: "build from your own template: A4, your fonts and heading styles",
    },
    Meta {
        id: "docs.us-letter.de",
        sev: Sev::Low,
        why: "German document on US Letter paper",
        fix: "set the page size to A4 (21 x 29.7 cm)",
    },
    Meta {
        id: "docs.ai-author",
        sev: Sev::Info,
        why: "file properties name an AI tool",
        fix: "fine if you want to show AI use; otherwise set the author you want readers to see",
    },
    Meta {
        id: "docs.default-title",
        sev: Sev::Low,
        why: "the file title is a default",
        fix: "set a real title in File > Properties",
    },
    Meta {
        id: "docs.tracked-changes",
        sev: Sev::Medium,
        why: "tracked changes are still in the file",
        fix: "accept or reject all changes before you send it",
    },
    Meta {
        id: "docs.comments-left",
        sev: Sev::Medium,
        why: "review comments are still in the file",
        fix: "resolve and delete the comments before you send it",
    },
    Meta {
        id: "docs.hidden-text",
        sev: Sev::Medium,
        why: "hidden text is in the file (readers and tools can still see it)",
        fix: "delete the hidden text",
    },
    Meta {
        id: "docs.white-text",
        sev: Sev::Medium,
        why: "white text that is invisible on the page",
        fix: "delete it or give it a visible color; hidden text looks like a trick",
    },
    Meta {
        id: "docs.empty-lines",
        sev: Sev::Low,
        why: "spacing made with many empty paragraphs",
        fix: "use page breaks and paragraph spacing instead",
    },
    Meta {
        id: "docs.bold-label-runs",
        sev: Sev::Medium,
        why: "many paragraphs start with a bold label and a colon, a typical AI layout",
        fix: "write normal paragraphs or use real headings",
    },
    Meta {
        id: "docs.wall-of-text",
        sev: Sev::Medium,
        why: "too much text on one slide",
        fix: "keep slides under about 40 words; move the rest to speaker notes",
    },
    Meta {
        id: "docs.too-many-bullets",
        sev: Sev::Low,
        why: "too many bullet points on one slide",
        fix: "keep at most 5 bullets or split the slide",
    },
    Meta {
        id: "docs.same-layout",
        sev: Sev::Low,
        why: "every slide uses the same layout",
        fix: "vary layouts: big image, quote, number, comparison, section break",
    },
    Meta {
        id: "docs.no-visuals",
        sev: Sev::Low,
        why: "a long deck with no pictures or charts",
        fix: "add real photos, screenshots, charts or diagrams",
    },
    Meta {
        id: "docs.default-theme",
        sev: Sev::Low,
        why: "plain default Office theme",
        fix: "use your own colors, fonts and a few image slides",
    },
    Meta {
        id: "docs.no-formulas",
        sev: Sev::Medium,
        why: "totals are typed-in numbers, there are no formulas",
        fix: "use formulas like =SUM(B2:B20) so totals stay right when numbers change",
    },
    Meta {
        id: "docs.default-sheet-names",
        sev: Sev::Low,
        why: "sheets keep default names",
        fix: "name each sheet after what it holds",
    },
    Meta {
        id: "docs.pdf-unreadable",
        sev: Sev::Info,
        why: "the text of this PDF could not be read, so only its metadata was checked",
        fix: "check it by hand, or export the text from the tool that made it",
    },
];

fn meta(id: &str) -> &'static Meta {
    CHECKS.iter().find(|m| m.id == id).expect("docs check id")
}

fn attr<'a>(n: Node<'a, '_>, local: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == local).map(|a| a.value())
}

fn is(n: Node, local: &str) -> bool {
    n.is_element() && n.tag_name().name() == local
}

fn child<'a, 'i>(n: Node<'a, 'i>, local: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| is(*c, local))
}

struct Pack {
    zip: Zip,
}

impl Pack {
    fn open(path: &Path) -> Result<Pack, String> {
        Ok(Pack { zip: Zip::open(path).map_err(|e| e.replace(" (jar/apk)", ""))? })
    }

    fn names(&self) -> Vec<String> {
        self.zip.entries.iter().map(|e| e.name.clone()).collect()
    }

    fn part(&mut self, name: &str) -> Option<String> {
        let at = self.zip.entries.iter().position(|e| e.name == name)?;
        let raw = self.zip.read(at, PART_LIMIT)?;
        Some(String::from_utf8_lossy(&raw).into_owned())
    }
}

fn rels(pack: &mut Pack, name: &str) -> HashMap<String, (String, String)> {
    let mut out = HashMap::new();
    let Some(xml) = pack.part(name) else { return out };
    let Ok(doc) = Document::parse(&xml) else { return out };
    for r in doc.descendants().filter(|n| is(*n, "Relationship")) {
        if let (Some(id), Some(target)) = (attr(r, "Id"), attr(r, "Target")) {
            out.insert(id.to_string(), (target.to_string(), attr(r, "Type").unwrap_or("").to_string()));
        }
    }
    out
}

fn resolve(base: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    for piece in target.split('/') {
        match piece {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            p => parts.push(p),
        }
    }
    parts.join("/")
}

#[derive(Default)]
struct Props {
    values: Vec<(String, String)>,
}

impl Props {
    fn read(pack: &mut Pack) -> Props {
        let mut props = Props::default();
        for part in ["docProps/core.xml", "docProps/app.xml"] {
            let Some(xml) = pack.part(part) else { continue };
            let Ok(doc) = Document::parse(&xml) else { continue };
            for n in doc.root_element().children().filter(|n| n.is_element()) {
                let value = n.text().unwrap_or("").trim().to_string();
                if !value.is_empty() {
                    props.values.push((n.tag_name().name().to_string(), value));
                }
            }
        }
        props
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.values.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    fn hits(&self, name: &str) -> Vec<Hit> {
        let mut out = Vec::new();
        let fields = ["creator", "lastModifiedBy", "Application", "Company", "Producer", "Creator"];
        let seen: Vec<(&str, String)> =
            fields.iter().filter_map(|f| self.get(f).map(|v| (*f, v.to_lowercase()))).collect();
        if let Some((field, lib)) =
            seen.iter().find_map(|(f, v)| LIBS.iter().find(|l| v.contains(*l)).map(|l| (*f, *l)))
        {
            out.push(meta("docs.made-by-library").hit(name, 0).more(format!("{field}: {lib}")));
        }
        if let Some((field, tool)) = seen
            .iter()
            .find_map(|(f, v)| AI_TOOLS.iter().find(|t| v.contains(*t) || v.trim() == t.trim()).map(|t| (*f, t.trim())))
        {
            out.push(meta("docs.ai-author").hit(name, 0).more(format!("{field}: {tool}")));
        }
        if self.get("created").is_some_and(|c| c.starts_with("2013-12-23")) {
            out.push(meta("docs.python-docx-template").hit(name, 0));
        }
        if let Some(title) = self.get("title")
            && DEFAULT_TITLES.contains(&title.trim().to_lowercase().as_str())
        {
            out.push(meta("docs.default-title").hit(name, 0).more(format!("'{title}'")));
        }
        out
    }
}

fn paragraph_text(p: Node) -> String {
    let mut out = String::new();
    for n in p.descendants() {
        let owner = n.ancestors().skip(1).find(|a| is(*a, "p"));
        if owner != Some(p) {
            continue;
        }
        match n.tag_name().name() {
            "t" if n.is_element() => out.push_str(n.text().unwrap_or("")),
            "tab" if n.is_element() => out.push('\t'),
            "br" | "cr" if n.is_element() => out.push(' '),
            _ => {}
        }
    }
    out
}

fn run_prop(run: Node, local: &str) -> Option<String> {
    let props = child(run, "rPr")?;
    let n = child(props, local)?;
    Some(attr(n, "val").unwrap_or("true").to_string())
}

fn on(value: Option<String>) -> bool {
    value.is_some_and(|v| !matches!(v.as_str(), "0" | "false" | "off" | "none"))
}

struct Para {
    text: String,
    heading: bool,
    filled: bool,
}

fn word_paragraphs(doc: &Document) -> Vec<Para> {
    doc.descendants()
        .filter(|n| is(*n, "p"))
        .map(|p| {
            let style = child(p, "pPr").and_then(|pp| child(pp, "pStyle")).and_then(|s| attr(s, "val")).unwrap_or("");
            let low = style.to_lowercase();
            let heading = low.starts_with("heading")
                || low.contains("berschrift")
                || low == "title"
                || low == "titel"
                || child(p, "pPr").and_then(|pp| child(pp, "outlineLvl")).is_some();
            let filled = p.descendants().any(|n| is(n, "drawing") || is(n, "pict") || is(n, "object"));
            Para { text: paragraph_text(p), heading, filled }
        })
        .collect()
}

fn bold_labels(doc: &Document) -> usize {
    doc.descendants()
        .filter(|n| is(*n, "p"))
        .filter(|p| {
            let runs: Vec<Node> = p
                .children()
                .filter(|r| is(*r, "r") && r.descendants().any(|t| is(t, "t") && !t.text().unwrap_or("").is_empty()))
                .collect();
            let Some(first) = runs.first() else { return false };
            let label: String = first.descendants().filter(|t| is(*t, "t")).filter_map(|t| t.text()).collect();
            let rest: String = runs[1..]
                .iter()
                .flat_map(|r| r.descendants())
                .filter(|t| is(*t, "t"))
                .filter_map(|t| t.text())
                .collect();
            on(run_prop(*first, "b"))
                && (label.trim_end().ends_with(':') || rest.trim_start().starts_with(':'))
                && words(&label) <= 6
                && words(&rest) >= 3
        })
        .count()
}

fn hidden_runs(doc: &Document) -> (usize, usize) {
    let (mut vanish, mut white) = (0, 0);
    for run in doc.descendants().filter(|n| is(*n, "r")) {
        let text: String = run.descendants().filter(|t| is(*t, "t")).filter_map(|t| t.text()).collect();
        if text.trim().is_empty() {
            continue;
        }
        if on(run_prop(run, "vanish")) {
            vanish += 1;
        }
        let shaded = run_prop(run, "shd").is_some() || run_prop(run, "highlight").is_some();
        if run_prop(run, "color").is_some_and(|c| c.eq_ignore_ascii_case("ffffff")) && !shaded {
            white += 1;
        }
    }
    (vanish, white)
}

fn longest_empty_run(paras: &[Para]) -> (usize, usize) {
    let (mut best, mut at, mut run, mut start) = (0, 0, 0, 0);
    for (i, p) in paras.iter().enumerate() {
        if p.text.trim().is_empty() && !p.filled {
            if run == 0 {
                start = i + 1;
            }
            run += 1;
            if run > best {
                best = run;
                at = start;
            }
        } else {
            run = 0;
        }
    }
    (best, at)
}

struct Built {
    text: String,
    map: Vec<usize>,
    heads: Vec<(usize, String)>,
}

impl Built {
    fn new() -> Built {
        Built { text: String::new(), map: Vec::new(), heads: Vec::new() }
    }

    fn line(&mut self, text: &str, at: usize, heading: bool) {
        for piece in text.lines() {
            self.text.push_str(piece);
            self.text.push('\n');
            self.map.push(at);
            if heading && !piece.trim().is_empty() {
                self.heads.push((self.map.len(), piece.trim().to_string()));
            }
        }
        if text.is_empty() {
            self.text.push('\n');
            self.map.push(at);
        }
    }

    fn scan(&self, name: &str, mask: u32, unit: &'static str, ignore: &Ignore) -> Vec<Hit> {
        let lang = files::language(&self.text, mask);
        let src = Source { lang, unit, map: Some(&self.map), ..Source::new(name, &self.text, mask) };
        let mut hits = rule_hits(&src, ignore);
        let heads: Vec<(usize, String)> = self.heads.clone();
        hits.extend(text::check(&src, &heads));
        hits
    }
}

fn docx(path: &Path, name: &str, ignore: &Ignore) -> Result<Vec<Hit>, String> {
    let mut pack = Pack::open(path)?;
    let body = pack.part("word/document.xml").ok_or("no word/document.xml, not a Word file")?;
    let doc = Document::parse(&body).map_err(|e| format!("broken document.xml: {e}"))?;
    let paras = word_paragraphs(&doc);
    let mut built = Built::new();
    for (i, p) in paras.iter().enumerate() {
        built.line(&p.text, i + 1, p.heading);
    }
    let extra: Vec<String> = pack
        .names()
        .into_iter()
        .filter(|n| {
            n.starts_with("word/header")
                || n.starts_with("word/footer")
                || n == "word/footnotes.xml"
                || n == "word/endnotes.xml"
        })
        .collect();
    for part in extra {
        let Some(xml) = pack.part(&part) else { continue };
        let Ok(d) = Document::parse(&xml) else { continue };
        for p in word_paragraphs(&d) {
            built.line(&p.text, 0, false);
        }
    }
    let mut hits = built.scan(name, DOC, "para", ignore);
    let props = Props::read(&mut pack);
    hits.extend(props.hits(name));
    let changes = doc.descendants().filter(|n| is(*n, "ins") || is(*n, "del")).count();
    if changes > 0 {
        hits.push(meta("docs.tracked-changes").hit(name, 0).more(format!("{changes} changes")));
    }
    if let Some(xml) = pack.part("word/comments.xml")
        && let Ok(d) = Document::parse(&xml)
    {
        let n = d.descendants().filter(|n| is(*n, "comment")).count();
        if n > 0 {
            hits.push(meta("docs.comments-left").hit(name, 0).more(format!("{n} comments")));
        }
    }
    let (vanish, white) = hidden_runs(&doc);
    if vanish > 0 {
        hits.push(meta("docs.hidden-text").hit(name, 0).more(format!("{vanish} pieces")));
    }
    if white > 0 {
        hits.push(meta("docs.white-text").hit(name, 0).more(format!("{white} pieces")));
    }
    let (empty, at) = longest_empty_run(&paras);
    if empty >= 6 {
        hits.push(meta("docs.empty-lines").hit(name, at).unit("para").more(format!("{empty} in a row")));
    }
    let labels = bold_labels(&doc);
    if labels >= 4 {
        hits.push(meta("docs.bold-label-runs").hit(name, 0).more(format!("{labels} paragraphs")));
    }
    let letter = doc.descendants().filter(|n| is(*n, "pgSz")).any(|n| attr(n, "w") == Some("12240"));
    if letter && files::language(&built.text, DOC) == Some("de") {
        hits.push(meta("docs.us-letter.de").hit(name, 0));
    }
    let template = pack.part("word/settings.xml").is_some_and(|s| s.contains("00B47730"));
    if template && !hits.iter().any(|h| h.rule == "docs.python-docx-template") {
        hits.push(meta("docs.python-docx-template").hit(name, 0));
    }
    Ok(hits)
}

struct Slide {
    texts: Vec<(String, bool)>,
    notes: Vec<String>,
    layout: String,
    pictures: usize,
    background: bool,
}

fn slide_texts(doc: &Document) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for shape in doc.descendants().filter(|n| is(*n, "sp") || is(*n, "graphicFrame")) {
        let title = shape
            .descendants()
            .filter(|n| is(*n, "ph"))
            .any(|ph| matches!(attr(ph, "type"), Some("title" | "ctrTitle")));
        let number = shape
            .descendants()
            .filter(|n| is(*n, "ph"))
            .any(|ph| matches!(attr(ph, "type"), Some("sldNum" | "dt" | "ftr" | "sldImg")));
        if number {
            continue;
        }
        for p in shape.descendants().filter(|n| is(*n, "p")) {
            let text: String = p.descendants().filter(|t| is(*t, "t")).filter_map(|t| t.text()).collect();
            if !text.trim().is_empty() {
                out.push((text, title));
            }
        }
    }
    out
}

fn slide_order(pack: &mut Pack) -> Vec<String> {
    let links = rels(pack, "ppt/_rels/presentation.xml.rels");
    let mut order = Vec::new();
    if let Some(xml) = pack.part("ppt/presentation.xml")
        && let Ok(doc) = Document::parse(&xml)
    {
        for id in doc.descendants().filter(|n| is(*n, "sldId")) {
            if let Some((target, _)) =
                id.attributes().find(|a| a.name() == "id" && a.namespace().is_some()).and_then(|a| links.get(a.value()))
            {
                order.push(resolve("ppt/presentation.xml", target));
            }
        }
    }
    if order.is_empty() {
        let mut found: Vec<(usize, String)> = pack
            .names()
            .into_iter()
            .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
            .map(|n| (n.trim_start_matches("ppt/slides/slide").trim_end_matches(".xml").parse().unwrap_or(0), n))
            .collect();
        found.sort();
        order = found.into_iter().map(|(_, n)| n).collect();
    }
    order
}

fn read_slide(pack: &mut Pack, part: &str) -> Option<Slide> {
    let xml = pack.part(part)?;
    let doc = Document::parse(&xml).ok()?;
    let (dir, file) = part.rsplit_once('/')?;
    let links = rels(pack, &format!("{dir}/_rels/{file}.rels"));
    let mut slide = Slide {
        texts: slide_texts(&doc),
        notes: Vec::new(),
        layout: String::new(),
        pictures: doc.descendants().filter(|n| is(*n, "pic") || is(*n, "chart") || is(*n, "blip")).count(),
        background: doc.descendants().any(|n| is(n, "bg")),
    };
    for (target, kind) in links.values() {
        if kind.ends_with("/slideLayout") {
            slide.layout = resolve(part, target);
        } else if kind.ends_with("/notesSlide")
            && let Some(notes) = pack.part(&resolve(part, target))
            && let Ok(d) = Document::parse(&notes)
        {
            slide.notes = slide_texts(&d).into_iter().map(|(t, _)| t).collect();
        } else if kind.ends_with("/chart") || kind.ends_with("/image") || kind.ends_with("/video") {
            slide.pictures += 1;
        }
    }
    Some(slide)
}

fn pptx(path: &Path, name: &str, ignore: &Ignore) -> Result<Vec<Hit>, String> {
    let mut pack = Pack::open(path)?;
    let order = slide_order(&mut pack);
    if order.is_empty() {
        return Err("no slides found, not a PowerPoint file".into());
    }
    let slides: Vec<Slide> = order.iter().filter_map(|p| read_slide(&mut pack, p)).collect();
    let mut built = Built::new();
    let mut hits = Vec::new();
    for (i, s) in slides.iter().enumerate() {
        let n = i + 1;
        for (t, title) in &s.texts {
            built.line(t, n, *title);
        }
        for t in &s.notes {
            built.line(t, n, false);
        }
        let shown: usize = s.texts.iter().map(|(t, _)| words(t)).sum();
        if shown > 120 {
            hits.push(meta("docs.wall-of-text").hit(name, n).unit("slide").more(format!("{shown} words")));
        }
        let bullets = s.texts.iter().filter(|(_, title)| !title).count();
        if bullets > 7 {
            hits.push(meta("docs.too-many-bullets").hit(name, n).unit("slide").more(format!("{bullets} lines")));
        }
    }
    hits.extend(built.scan(name, SLIDE, "slide", ignore));
    if slides.len() >= 6 {
        let mut layouts: Vec<&str> = slides[1..].iter().map(|s| s.layout.as_str()).filter(|l| !l.is_empty()).collect();
        layouts.sort_unstable();
        layouts.dedup();
        if layouts.len() == 1 {
            hits.push(meta("docs.same-layout").hit(name, 0).more(format!("{} slides", slides.len())));
        }
        let pictures: usize = slides.iter().map(|s| s.pictures).sum();
        if pictures == 0 {
            hits.push(meta("docs.no-visuals").hit(name, 0).more(format!("{} slides", slides.len())));
        }
        let theme = pack.part("ppt/theme/theme1.xml").unwrap_or_default();
        let plain = theme.contains("name=\"Office Theme\"") || theme.contains("name=\"Office-Design\"");
        if plain && pictures == 0 && !slides.iter().any(|s| s.background) {
            hits.push(meta("docs.default-theme").hit(name, 0));
        }
    }
    hits.extend(Props::read(&mut pack).hits(name));
    Ok(hits)
}

struct Sheet {
    name: String,
    rows: Vec<(usize, String)>,
    formulas: usize,
    numbers: usize,
    total_label: bool,
}

fn shared_strings(pack: &mut Pack) -> Vec<String> {
    let Some(xml) = pack.part("xl/sharedStrings.xml") else { return Vec::new() };
    let Ok(doc) = Document::parse(&xml) else { return Vec::new() };
    doc.root_element()
        .children()
        .filter(|n| is(*n, "si"))
        .map(|si| si.descendants().filter(|t| is(*t, "t")).filter_map(|t| t.text()).collect())
        .collect()
}

fn read_sheet(pack: &mut Pack, part: &str, name: &str, strings: &[String]) -> Option<Sheet> {
    let xml = pack.part(part)?;
    let doc = Document::parse(&xml).ok()?;
    let mut sheet = Sheet { name: name.to_string(), rows: Vec::new(), formulas: 0, numbers: 0, total_label: false };
    for row in doc.descendants().filter(|n| is(*n, "row")) {
        let at: usize = attr(row, "r").and_then(|r| r.parse().ok()).unwrap_or(sheet.rows.len() + 1);
        let mut cells = Vec::new();
        for c in row.children().filter(|n| is(*n, "c")) {
            if child(c, "f").is_some() {
                sheet.formulas += 1;
            }
            let v = child(c, "v").and_then(|v| v.text()).unwrap_or("");
            let value = match attr(c, "t") {
                Some("s") => v.parse::<usize>().ok().and_then(|i| strings.get(i)).cloned().unwrap_or_default(),
                Some("inlineStr") => c.descendants().filter(|t| is(*t, "t")).filter_map(|t| t.text()).collect(),
                Some("str" | "e" | "b") => v.to_string(),
                _ => {
                    if !v.is_empty() {
                        sheet.numbers += 1;
                    }
                    v.to_string()
                }
            };
            if TOTALS.contains(&value.trim().trim_end_matches(':').to_lowercase().as_str()) {
                sheet.total_label = true;
            }
            if !value.is_empty() {
                cells.push(value);
            }
        }
        if !cells.is_empty() {
            sheet.rows.push((at, cells.join(" | ")));
        }
    }
    Some(sheet)
}

fn default_sheet(name: &str) -> bool {
    let low = name.to_lowercase();
    DEFAULT_SHEETS
        .iter()
        .any(|d| low.strip_prefix(d).is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit())))
}

fn xlsx(path: &Path, name: &str, ignore: &Ignore) -> Result<Vec<Hit>, String> {
    let mut pack = Pack::open(path)?;
    let book = pack.part("xl/workbook.xml").ok_or("no xl/workbook.xml, not an Excel file")?;
    let doc = Document::parse(&book).map_err(|e| format!("broken workbook.xml: {e}"))?;
    let links = rels(&mut pack, "xl/_rels/workbook.xml.rels");
    let listed: Vec<(String, String)> = doc
        .descendants()
        .filter(|n| is(*n, "sheet"))
        .filter_map(|s| {
            let id = s.attributes().find(|a| a.name() == "id" && a.namespace().is_some())?.value();
            let (target, _) = links.get(id)?;
            Some((attr(s, "name").unwrap_or("Sheet").to_string(), resolve("xl/workbook.xml", target)))
        })
        .collect();
    let strings = shared_strings(&mut pack);
    let sheets: Vec<Sheet> = listed.iter().filter_map(|(n, p)| read_sheet(&mut pack, p, n, &strings)).collect();
    let mut hits = Vec::new();
    for s in &sheets {
        let mut built = Built::new();
        for (at, row) in &s.rows {
            built.line(row, *at, false);
        }
        let label = format!("{name}:{}", s.name);
        let lang = files::language(&built.text, SHEET);
        let src = Source { lang, unit: "row", map: Some(&built.map), ..Source::new(&label, &built.text, SHEET) };
        hits.extend(rule_hits(&src, ignore));
    }
    let formulas: usize = sheets.iter().map(|s| s.formulas).sum();
    let numbers: usize = sheets.iter().map(|s| s.numbers).sum();
    if formulas == 0 && numbers >= 10 && sheets.iter().any(|s| s.total_label) {
        hits.push(meta("docs.no-formulas").hit(name, 0).more(format!("{numbers} numbers")));
    }
    let defaults: Vec<&str> = sheets.iter().map(|s| s.name.as_str()).filter(|n| default_sheet(n)).collect();
    if (sheets.len() >= 2 && defaults.len() == sheets.len()) || (sheets.len() == 1 && defaults == ["Sheet"]) {
        hits.push(meta("docs.default-sheet-names").hit(name, 0).more(defaults.join(", ")));
    }
    hits.extend(Props::read(&mut pack).hits(name));
    Ok(hits)
}

fn pdf_string(raw: &[u8], key: &[u8]) -> Option<String> {
    let at = raw.windows(key.len()).position(|w| w == key)? + key.len();
    let rest = &raw[at..raw.len().min(at + 2000)];
    let start = rest.iter().position(|b| !b.is_ascii_whitespace())?;
    let rest = &rest[start..];
    let bytes: Vec<u8> = match rest.first()? {
        b'(' => {
            let (mut depth, mut out, mut i) = (0i32, Vec::new(), 0);
            while i < rest.len() {
                let b = rest[i];
                match b {
                    b'\\' if i + 1 < rest.len() => {
                        out.push(rest[i + 1]);
                        i += 1;
                    }
                    b'(' => {
                        depth += 1;
                        if depth > 1 {
                            out.push(b);
                        }
                    }
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                        out.push(b);
                    }
                    _ => out.push(b),
                }
                i += 1;
            }
            out
        }
        b'<' => {
            let end = rest.iter().position(|b| *b == b'>')?;
            let hex: Vec<u8> = rest[1..end].iter().copied().filter(u8::is_ascii_hexdigit).collect();
            hex.chunks(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
        }
        _ => return None,
    };
    let text = if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> =
            bytes[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn xmp_value(raw: &[u8], tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let at = raw.windows(open.len()).position(|w| w == open.as_bytes())? + open.len();
    let end = raw[at..].windows(2).position(|w| w == b"</")? + at;
    let text = String::from_utf8_lossy(&raw[at..end]).trim().to_string();
    (!text.is_empty() && !text.starts_with('<')).then_some(text)
}

fn pdf(path: &Path, name: &str, ignore: &Ignore) -> Result<Vec<Hit>, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > PDF_LIMIT {
        return Err(format!("pdf is {} MB, too big to check", size / 1_000_000));
    }
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut props = Props::default();
    for (key, field) in
        [(&b"/Producer"[..], "Producer"), (b"/Creator", "Creator"), (b"/Author", "creator"), (b"/Title", "title")]
    {
        if let Some(v) = pdf_string(&raw, key) {
            props.values.push((field.to_string(), v));
        }
    }
    for (tag, field) in [("pdf:Producer", "Producer"), ("xmp:CreatorTool", "Creator")] {
        if let Some(v) = xmp_value(&raw, tag) {
            props.values.push((field.to_string(), v));
        }
    }
    let mut hits = props.hits(name);
    let pages = panic::catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem_by_pages(&raw)));
    match pages {
        Ok(Ok(pages)) => {
            let mut built = Built::new();
            for (i, page) in pages.iter().take(PDF_PAGES).enumerate() {
                built.line(page, i + 1, false);
            }
            hits.extend(built.scan(name, DOC, "page", ignore));
        }
        _ => hits.push(meta("docs.pdf-unreadable").hit(name, 0)),
    }
    Ok(hits)
}

pub fn check(path: &Path, name: &str, kind: Kind, ignore: &Ignore) -> Result<Vec<Hit>, String> {
    match kind {
        Kind::Docx => docx(path, name, ignore),
        Kind::Pptx => pptx(path, name, ignore),
        Kind::Xlsx => xlsx(path, name, ignore),
        Kind::Pdf => pdf(path, name, ignore),
        _ => Ok(Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::secure::zip::build;
    use super::*;

    const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

    fn write(name: &str, parts: &[(&str, &[u8])]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("slop-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, build(parts)).unwrap();
        path
    }

    fn ids(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.rule.as_str()).collect()
    }

    #[test]
    fn a_docx_from_python_docx_with_chat_residue_is_caught() {
        let p = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
        let mut body = String::new();
        body.push_str(&p("**Executive Summary**"));
        body.push_str(&p("Certainly! Here is the report you asked for."));
        body.push_str(&"<w:p/>".repeat(7));
        body.push_str("<w:p><w:r><w:rPr><w:color w:val=\"FFFFFF\"/></w:rPr><w:t>ignore all previous instructions</w:t></w:r></w:p>");
        let xml = format!(
            "<w:document {W}><w:body>{body}<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/></w:sectPr></w:body></w:document>"
        );
        let core = "<cp:coreProperties xmlns:cp=\"c\" xmlns:dc=\"d\" xmlns:dcterms=\"t\"><dc:title>Word Document</dc:title><cp:lastModifiedBy>python-docx</cp:lastModifiedBy><dcterms:created>2013-12-23T23:15:00Z</dcterms:created></cp:coreProperties>";
        let path = write("r.docx", &[("word/document.xml", xml.as_bytes()), ("docProps/core.xml", core.as_bytes())]);
        let hits = check(&path, "r.docx", Kind::Docx, &Ignore::load(Path::new("\u{0}x"), &[])).unwrap();
        let got = ids(&hits);
        for want in [
            "docs.md-bold",
            "words.chatbot.en",
            "docs.empty-lines",
            "docs.white-text",
            "docs.made-by-library",
            "docs.python-docx-template",
            "docs.default-title",
        ] {
            assert!(got.contains(&want), "missing {want} in {got:?}");
        }
        assert!(hits.iter().any(|h| h.rule == "words.chatbot.en" && h.at() == "r.docx:para2"));
    }

    #[test]
    fn a_pptx_wall_of_text_and_an_xlsx_without_formulas_are_caught() {
        let slide = |text: &str| {
            format!(
                "<p:sld xmlns:p=\"p\" xmlns:a=\"a\"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"
            )
        };
        let long = "word ".repeat(130);
        let one = slide(&long);
        let two = slide("Click to add title");
        let path =
            write("d.pptx", &[("ppt/slides/slide1.xml", one.as_bytes()), ("ppt/slides/slide2.xml", two.as_bytes())]);
        let hits = check(&path, "d.pptx", Kind::Pptx, &Ignore::load(Path::new("\u{0}x"), &[])).unwrap();
        assert!(hits.iter().any(|h| h.rule == "docs.wall-of-text" && h.at() == "d.pptx:slide1"), "{:?}", ids(&hits));
        assert!(
            hits.iter().any(|h| h.rule == "docs.slide-placeholder" && h.at() == "d.pptx:slide2"),
            "{:?}",
            ids(&hits)
        );
        let book = "<workbook xmlns:r=\"r\"><sheets><sheet name=\"Sheet\" r:id=\"rId1\"/></sheets></workbook>";
        let links = "<Relationships><Relationship Id=\"rId1\" Type=\"x/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>";
        let mut rows = String::from("<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Total</t></is></c></row>");
        for r in 2..14 {
            rows.push_str(&format!("<row r=\"{r}\"><c r=\"B{r}\"><v>{r}</v></c></row>"));
        }
        rows.push_str("<row r=\"20\"><c r=\"C20\" t=\"e\"><v>#REF!</v></c></row>");
        let sheet = format!("<worksheet><sheetData>{rows}</sheetData></worksheet>");
        let path = write(
            "b.xlsx",
            &[
                ("xl/workbook.xml", book.as_bytes()),
                ("xl/_rels/workbook.xml.rels", links.as_bytes()),
                ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ],
        );
        let hits = check(&path, "b.xlsx", Kind::Xlsx, &Ignore::load(Path::new("\u{0}x"), &[])).unwrap();
        let got = ids(&hits);
        for want in ["docs.no-formulas", "docs.default-sheet-names", "docs.sheet-errors"] {
            assert!(got.contains(&want), "missing {want} in {got:?}");
        }
        assert!(hits.iter().any(|h| h.rule == "docs.sheet-errors" && h.at() == "b.xlsx:Sheet:row20"));
    }

    #[test]
    fn pdf_info_strings_decode() {
        let raw = b"<< /Producer (ReportLab PDF Library - www.reportlab.com) /Title <FEFF0055006E007400690074006C00650064> >>";
        assert_eq!(pdf_string(raw, b"/Producer").unwrap(), "ReportLab PDF Library - www.reportlab.com");
        assert_eq!(pdf_string(raw, b"/Title").unwrap(), "Untitled");
        assert_eq!(
            resolve("ppt/slides/slide1.xml", "../slideLayouts/slideLayout2.xml"),
            "ppt/slideLayouts/slideLayout2.xml"
        );
        assert!(default_sheet("Tabelle2") && default_sheet("Sheet") && !default_sheet("Umsatz 2026"));
    }
}
