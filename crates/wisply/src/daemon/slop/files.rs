use std::path::Path;

use regex::Regex;

use super::rules::{
    CI, CLIENT, CODE, CONFIG, CSS, DOC, HTML, MAIL, MARKUP, PROSE, README, RULES, SERVER, SHEET, SLIDE, SOCIAL, SQL,
    TEXTS, tag,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Docx,
    Pptx,
    Xlsx,
    Pdf,
    Image,
    Video,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Class {
    pub kind: Kind,
    pub mask: u32,
    pub hash: bool,
}

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "dist",
    "build",
    "out",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".output",
    ".astro",
    "coverage",
    "vendor",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".git",
    ".turbo",
    ".vercel",
    ".netlify",
    ".cache",
    ".expo",
    "storybook-static",
];
const SKIP_FILES: &[&str] = &[
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lockb",
    "bun.lock",
    "cargo.lock",
    "poetry.lock",
    "composer.lock",
    "gemfile.lock",
    "uv.lock",
    "pipfile.lock",
    "go.sum",
    "changelog.md",
    "license",
    "license.md",
    "license.txt",
    "third_party_notices.md",
];
const TEST_DIRS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "spec",
    "specs",
    "fixtures",
    "fixture",
    "mocks",
    "__mocks__",
    "stories",
    "e2e",
    "cypress",
    "playwright",
    "testdata",
];
const SERVER_DIRS: &[&str] = &[
    "api",
    "server",
    "servers",
    "backend",
    "routes",
    "controllers",
    "middleware",
    "middlewares",
    "functions",
    "workers",
    "cron",
    "scripts",
    "convex",
    "trpc",
    "handlers",
    "lambda",
    "edge-functions",
];
const SERVER_STEMS: &[&str] = &["server", "middleware", "route", "worker", "app.server", "entry.server"];
const SERVER_SNIFF: &[&str] = &[
    "\"use server\"",
    "'use server'",
    "from \"express\"",
    "from 'express'",
    "require(\"express\")",
    "require('express')",
    "from \"fastify\"",
    "from 'fastify'",
    "from \"hono\"",
    "from 'hono'",
    "from \"next/server\"",
    "from 'next/server'",
    "server-only",
    "export async function GET",
    "export async function POST",
    "Deno.serve",
    "createServer(",
    "app.listen(",
];
const CLIENT_SNIFF: &[&str] = &["\"use client\"", "'use client'"];
const CONFIG_STEMS: &[&str] = &[
    "next.config",
    "vite.config",
    "nuxt.config",
    "astro.config",
    "svelte.config",
    "tailwind.config",
    "webpack.config",
    "postcss.config",
    "eslint.config",
    "vitest.config",
    "playwright.config",
    "jest.config",
    "remix.config",
];
const WEB_TAGS: &[&str] = &["next", "vite", "react", "vue", "svelte", "astro"];
const DEP_TAGS: &[(&str, &str)] = &[
    ("next", "next"),
    ("vite", "vite"),
    ("react", "react"),
    ("vue", "vue"),
    ("svelte", "svelte"),
    ("astro", "astro"),
    ("@supabase/supabase-js", "supabase"),
    ("@supabase/ssr", "supabase"),
    ("firebase", "firebase"),
    ("firebase-admin", "firebase"),
    ("prisma", "prisma"),
    ("@prisma/client", "prisma"),
    ("tailwindcss", "tailwind"),
    ("stripe", "stripe"),
    ("@stripe/stripe-js", "stripe"),
    ("express", "express"),
];
const AREAS: &[&str] = &["look", "words", "docs", "launch", "code", "sec", "speed", "media"];

pub fn lower_name(name: &str) -> (String, String) {
    let low = name.replace('\\', "/").to_lowercase();
    let file = low.rsplit('/').next().unwrap_or(&low).to_string();
    (low, file)
}

fn dirs(low: &str) -> impl Iterator<Item = &str> {
    let mut parts: Vec<&str> = low.split('/').collect();
    parts.pop();
    parts.into_iter()
}

pub fn skipped(name: &str) -> bool {
    let (low, file) = lower_name(name);
    dirs(&low).any(|d| SKIP_DIRS.contains(&d))
        || SKIP_FILES.contains(&file.as_str())
        || [".min.js", ".min.css", ".map", ".d.ts", ".snap", ".lock", ".tsv"].iter().any(|e| file.ends_with(e))
        || low.contains("/public/build/")
        || low.starts_with("public/build/")
}

pub fn is_test(name: &str) -> bool {
    let (low, file) = lower_name(name);
    dirs(&low).any(|d| TEST_DIRS.contains(&d))
        || file.starts_with("test_")
        || [".test.", ".spec.", ".stories.", ".story.", "_test.", ".cy."].iter().any(|m| file.contains(m))
}

pub fn web_project(tags: u32) -> bool {
    WEB_TAGS.iter().any(|t| tags & tag(t) != 0)
}

fn head(text: &str) -> &str {
    let mut end = text.len().min(6000);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn side(low: &str, file: &str, text: &str, tags: u32, markup: bool) -> u32 {
    let top = head(text);
    if CLIENT_SNIFF.iter().any(|s| top.contains(s)) {
        return CLIENT;
    }
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let stem = stem.trim_start_matches('+');
    if dirs(low).any(|d| SERVER_DIRS.contains(&d))
        || SERVER_STEMS.contains(&stem)
        || stem.ends_with(".server")
        || SERVER_SNIFF.iter().any(|s| top.contains(s))
    {
        return SERVER;
    }
    if tags & tag("next") != 0 && dirs(low).any(|d| d == "app") && markup {
        return SERVER;
    }
    if markup || web_project(tags) { CLIENT } else { 0 }
}

pub fn classify(name: &str, text: &str, tags: u32) -> Option<Class> {
    let (low, file) = lower_name(name);
    let ext = file.rsplit_once('.').map_or("", |(_, e)| e);
    let plain = |mask: u32, hash: bool| Some(Class { kind: Kind::Text, mask, hash });
    let binary = |kind: Kind, mask: u32| Some(Class { kind, mask, hash: false });
    let in_workflows = low.starts_with(".github/workflows/") || low.contains("/.github/workflows/");
    if (in_workflows && matches!(ext, "yml" | "yaml")) || file == ".gitlab-ci.yml" || file == "bitbucket-pipelines.yml"
    {
        return plain(CI | CONFIG, true);
    }
    let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
    if CONFIG_STEMS.iter().any(|c| stem == *c || stem.starts_with(&format!("{c}."))) {
        return plain(CODE | CONFIG, false);
    }
    if file == "dockerfile" || file.starts_with("dockerfile.") || file.starts_with(".env") || file == "procfile" {
        return plain(CONFIG, true);
    }
    let readme = file.starts_with("readme");
    match ext {
        "docx" | "docm" | "dotx" => binary(Kind::Docx, DOC),
        "pptx" | "potx" | "pptm" => binary(Kind::Pptx, SLIDE),
        "xlsx" | "xlsm" => binary(Kind::Xlsx, SHEET),
        "pdf" => binary(Kind::Pdf, DOC),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "heic" => binary(Kind::Image, 0),
        "mp4" | "mov" | "m4v" | "webm" | "mkv" => binary(Kind::Video, 0),
        "html" | "htm" => plain(MARKUP | HTML, false),
        "php" => plain(MARKUP | HTML | CODE | SERVER, true),
        "erb" | "ejs" | "hbs" | "handlebars" | "njk" | "liquid" | "twig" | "jinja" | "j2" | "mustache" | "pug" => {
            plain(MARKUP | HTML, false)
        }
        "jsx" | "tsx" => plain(MARKUP | CODE | side(&low, &file, text, tags, true), false),
        "vue" | "svelte" | "astro" => plain(MARKUP | CSS | CODE | side(&low, &file, text, tags, true), false),
        "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" => plain(CODE | side(&low, &file, text, tags, false), false),
        "css" | "scss" | "sass" | "less" | "styl" | "pcss" => plain(CSS, false),
        "py" | "rb" => plain(CODE | SERVER, true),
        "go" | "java" | "kt" | "kts" | "cs" | "rs" | "swift" | "dart" | "scala" | "ex" | "exs" => {
            plain(CODE | SERVER, false)
        }
        "sh" | "bash" | "zsh" | "ps1" | "fish" => plain(CODE, true),
        "sql" | "prisma" => plain(SQL, false),
        "rules" => plain(RULES, false),
        "json" | "jsonc" | "webmanifest" => {
            plain(CONFIG | if file == "database.rules.json" { RULES } else { 0 }, false)
        }
        "yml" | "yaml" | "toml" | "ini" | "cfg" | "conf" | "properties" | "env" => plain(CONFIG, true),
        "md" | "markdown" | "mdx" => {
            plain(if readme { README } else { PROSE } | if ext == "mdx" { MARKUP } else { 0 }, false)
        }
        "txt" | "rst" | "adoc" | "org" | "text" => plain(if readme { README } else { PROSE }, false),
        "eml" => plain(MAIL, false),
        "srt" | "vtt" => plain(SOCIAL, false),
        "csv" => plain(SHEET, false),
        _ => None,
    }
}

pub fn mask_for(word: &str) -> Option<u32> {
    Some(match word {
        "social" | "tiktok" | "discord" | "post" | "caption" => SOCIAL,
        "mail" | "email" => MAIL,
        "readme" | "md" | "markdown" => README,
        "doc" | "docx" | "pdf" | "report" => DOC,
        "slide" | "slides" | "pptx" => SLIDE,
        "prose" | "text" | "essay" | "blog" | "store" => PROSE,
        "web" | "html" | "page" | "site" => MARKUP | HTML,
        _ => return None,
    })
}

const EN_WORDS: &[&str] = &[
    "the", "and", "you", "your", "with", "that", "are", "our", "we", "will", "have", "more", "all", "what", "how",
    "about", "into", "them", "their", "which", "would", "there", "been", "were", "when", "can", "it's", "don't",
];
const DE_WORDS: &[&str] = &[
    "und", "der", "die", "das", "nicht", "mit", "für", "ist", "ein", "eine", "sie", "wir", "ihr", "ihre", "auf", "den",
    "dem", "zu", "von", "auch", "sich", "oder", "wie", "bei", "noch", "nur", "aus", "kann", "werden", "sind", "unsere",
    "jetzt", "mehr", "dass", "wenn", "deine", "dein", "ich",
];

pub fn language(text: &str, mask: u32) -> Option<&'static str> {
    if mask & (MARKUP | TEXTS) == 0 {
        return None;
    }
    let (mut en, mut de, mut all) = (0usize, 0usize, 0usize);
    for word in text.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == 'ß')).take(200_000) {
        all += usize::from(!word.is_empty());
        if word.is_empty() || word.len() > 7 {
            continue;
        }
        let w = word.to_lowercase();
        if EN_WORDS.contains(&w.as_str()) {
            en += 1;
        } else if DE_WORDS.contains(&w.as_str()) {
            de += 1;
        }
    }
    // A post or a mail is short: 3 small words decide there, 6 in a page.
    let need = (all / 10).clamp(3, 6);
    if de >= need && de * 10 > en * 14 {
        Some("de")
    } else if en >= need && en * 10 > de * 14 {
        Some("en")
    } else {
        None
    }
}

pub fn tags_of(root: &Path, names: &[String]) -> u32 {
    let mut tags = 0u32;
    for name in names {
        let (low, file) = lower_name(name);
        if skipped(name) {
            continue;
        }
        if file == "package.json" && !low.contains("node_modules") {
            let Ok(text) = std::fs::read_to_string(root.join(name)) else { continue };
            let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            for key in ["dependencies", "devDependencies"] {
                if let Some(deps) = json.get(key).and_then(|d| d.as_object()) {
                    for (dep, word) in DEP_TAGS {
                        if deps.contains_key(*dep) {
                            tags |= tag(word);
                        }
                    }
                }
            }
        }
        if low.starts_with("supabase/") || low.contains("/supabase/") {
            tags |= tag("supabase");
        }
        if file == "firebase.json" || file == "firestore.rules" || file == "database.rules.json" {
            tags |= tag("firebase");
        }
        if file == "schema.prisma" {
            tags |= tag("prisma");
        }
        if file.starts_with("tailwind.config") {
            tags |= tag("tailwind");
        }
        if file.starts_with("next.config") {
            tags |= tag("next") | tag("react");
        }
        if file.starts_with("vite.config") {
            tags |= tag("vite");
        }
        if (file == "requirements.txt" || file == "pyproject.toml")
            && let Ok(text) = std::fs::read_to_string(root.join(name))
        {
            let low = text.to_lowercase();
            for (dep, word) in [("supabase", "supabase"), ("stripe", "stripe"), ("firebase", "firebase")] {
                if low.contains(dep) {
                    tags |= tag(word);
                }
            }
        }
    }
    tags
}

pub struct Ignore {
    paths: Vec<Regex>,
    rules: Vec<String>,
    packages: Vec<String>,
}

fn glob_regex(pattern: &str) -> Option<Regex> {
    let anchored = pattern.starts_with('/') || pattern.trim_end_matches('/').contains('/');
    let body = pattern.trim_start_matches('/').trim_end_matches('/');
    if body.is_empty() {
        return None;
    }
    let mut out = String::new();
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' if chars.get(i + 1) == Some(&'*') => {
                if chars.get(i + 2) == Some(&'/') {
                    out.push_str("(.*/)?");
                    i += 3;
                } else {
                    out.push_str(".*");
                    i += 2;
                }
                continue;
            }
            '*' => out.push_str("[^/]*"),
            '?' => out.push_str("[^/]"),
            c => out.push_str(&regex::escape(&c.to_string())),
        }
        i += 1;
    }
    let full = if anchored { format!("^{out}(/.*)?$") } else { format!("(^|/){out}(/.*)?$") };
    Regex::new(&format!("(?i){full}")).ok()
}

fn rule_word(line: &str) -> bool {
    let first = line.split('.').next().unwrap_or("");
    AREAS.contains(&first) && line.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

impl Ignore {
    pub fn load(root: &Path, skip: &[String]) -> Ignore {
        let mut ignore = Ignore { paths: Vec::new(), rules: Vec::new(), packages: Vec::new() };
        let text = std::fs::read_to_string(root.join(".slopignore")).unwrap_or_default();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(name) = line.strip_prefix("package:") {
                ignore.packages.push(name.trim().to_lowercase());
                continue;
            }
            let line = line.strip_prefix("rule:").map_or(line, str::trim);
            if rule_word(line) {
                ignore.rules.push(line.to_string());
            } else if let Some(re) = glob_regex(line) {
                ignore.paths.push(re);
            }
        }
        ignore.rules.extend(skip.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()));
        ignore
    }

    pub fn path(&self, name: &str) -> bool {
        let name = name.replace('\\', "/");
        self.paths.iter().any(|re| re.is_match(&name))
    }

    pub fn package(&self, name: &str) -> bool {
        self.packages.iter().any(|p| p.eq_ignore_ascii_case(name))
    }

    pub fn rule(&self, id: &str) -> bool {
        self.rules.iter().any(|r| id == r || (id.starts_with(r.as_str()) && id.as_bytes().get(r.len()) == Some(&b'.')))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_get_the_right_scope_and_side() {
        let next = tag("next") | tag("react");
        let c = |n: &str, t: &str| classify(n, t, next).map(|c| c.mask).unwrap_or(0);
        assert_eq!(c("src/components/Hero.tsx", ""), MARKUP | CODE | CLIENT);
        assert_eq!(c("app/page.tsx", "export default function Page() {}"), MARKUP | CODE | SERVER);
        assert_eq!(c("app/page.tsx", "\"use client\";\n"), MARKUP | CODE | CLIENT);
        assert_eq!(c("app/api/chat/route.ts", ""), CODE | SERVER);
        assert_eq!(c("src/lib/observer.ts", ""), CODE | CLIENT);
        assert_eq!(c("server.js", ""), CODE | SERVER);
        assert_eq!(c(".github/workflows/ci.yml", ""), CI | CONFIG);
        assert_eq!(c("next.config.mjs", ""), CODE | CONFIG);
        assert_eq!(c("README.md", ""), README);
        assert_eq!(c("docs/guide.md", ""), PROSE);
        assert_eq!(c("supabase/migrations/1_init.sql", ""), SQL);
        assert_eq!(c(".env.local", ""), CONFIG);
        assert_eq!(classify("report.docx", "", 0).map(|c| c.kind), Some(Kind::Docx));
        assert_eq!(classify("logo.svg", "", 0), None);
        assert!(skipped("node_modules/x/index.js") && skipped("dist/app.min.js") && !skipped("src/app.js"));
        assert!(is_test("src/__tests__/a.ts") && is_test("api/user.test.ts") && is_test("test_api.py"));
        assert!(!is_test("src/latest.ts") && !is_test("src/contest.py"));
    }

    #[test]
    fn language_and_ignore_rules() {
        assert_eq!(
            language("Wir bauen das und die Seite ist nicht fertig, aber wir sind auch noch dabei.", PROSE),
            Some("de")
        );
        assert_eq!(
            language("We build the site and you will see what our team can do with your data.", PROSE),
            Some("en")
        );
        assert_eq!(language("the and the and the", CODE), None);
        let post =
            "In today's fast-paced world, let's delve into the landscape of AI. It's not just a tool, it's a shift.";
        assert_eq!(language(post, PROSE), Some("en"));
        assert_eq!(language("Wir sind jetzt live, und das ist erst der Anfang.", PROSE), Some("de"));
        assert_eq!(language("ok the", PROSE), None);
        let dir = std::env::temp_dir().join(format!("slop-ignore-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".slopignore"), "# mine\ndocs/\n*.generated.ts\nlook.purple-gradient\nrule: words\n")
            .unwrap();
        let ig = Ignore::load(&dir, &["speed".into()]);
        assert!(ig.path("docs/a.md") && ig.path("src/x.generated.ts") && !ig.path("src/docs.ts"));
        assert!(ig.rule("look.purple-gradient") && ig.rule("words.delve.en") && ig.rule("speed.gif"));
        assert!(!ig.rule("look.purple-gradient-css") && !ig.rule("look.glass"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
