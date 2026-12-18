use std::collections::BTreeSet;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;

use super::files;
use super::report::{Hit, Meta, Sev};
use super::rules::{CODE, CSS, MARKUP, tag};

const SITE: &str = "(site)";
const GIANT_MARKUP: usize = 600;
const GIANT_CODE: usize = 1200;
const LOOP_REACH: usize = 15;
const SERVED: &[&str] = &["public/", "static/", "assets/", "src/assets/", "app/", "www/", "img/", "images/", "media/"];
const GENERATED: &[&str] =
    &["generated", "database.types", "supabase.ts", "graphql.ts", "schema.d", ".pb.", "_pb2", "migrations/"];

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "launch.no-favicon",
        sev: Sev::Low,
        why: "no favicon, the browser tab shows a blank default icon",
        fix: "add favicon.ico or icon.svg plus a 180x180 apple-touch-icon",
    },
    Meta {
        id: "launch.no-og",
        sev: Sev::Low,
        why: "no Open Graph tags, shared links show no title or picture",
        fix: "add og:title, og:description and a 1200x630 og:image",
    },
    Meta {
        id: "launch.no-robots",
        sev: Sev::Low,
        why: "no robots.txt",
        fix: "add robots.txt that allows crawling and names the sitemap",
    },
    Meta {
        id: "launch.no-sitemap",
        sev: Sev::Info,
        why: "no sitemap",
        fix: "add sitemap.xml (or the sitemap plugin of your framework)",
    },
    Meta {
        id: "launch.no-impressum.de",
        sev: Sev::Medium,
        why: "German site without an Impressum (legal notice)",
        fix: "add an Impressum page and link it in the footer of every page",
    },
    Meta {
        id: "launch.no-privacy.de",
        sev: Sev::Medium,
        why: "German site without a Datenschutzerklärung (privacy page)",
        fix: "add a privacy page and link it in the footer of every page",
    },
    Meta {
        id: "launch.stale-year",
        sev: Sev::Low,
        why: "the copyright year is out of date, the site looks abandoned",
        fix: "show the current year, e.g. new Date().getFullYear()",
    },
    Meta {
        id: "look.no-reduced-motion",
        sev: Sev::Low,
        why: "animations ignore the 'reduce motion' setting",
        fix: "wrap them in @media (prefers-reduced-motion: no-preference) or use motion-safe:/useReducedMotion",
    },
    Meta {
        id: "look.icon-mix",
        sev: Sev::Low,
        why: "several icon sets are mixed, the icons do not match",
        fix: "pick one icon set and use it everywhere",
    },
    Meta {
        id: "look.combo-ai-default",
        sev: Sev::Medium,
        why: "purple gradient plus gradient text or glow: the classic AI landing page look",
        fix: "pick one brand color, solid buttons, plain text; see styles.md for 3 directions",
    },
    Meta {
        id: "look.combo-template",
        sev: Sev::Medium,
        why: "centered hero, three feature cards and a generic call to action: the default AI layout",
        fix: "lead with the product itself: a real screenshot, a demo or one strong number",
    },
    Meta {
        id: "look.combo-editorial",
        sev: Sev::Low,
        why: "cream background with a serif display font: the newer AI 'editorial' default",
        fix: "choose colors and type from the brand, not from the trend",
    },
    Meta {
        id: "code.giant-file",
        sev: Sev::Low,
        why: "one very large file, hard to review and to change safely",
        fix: "split it into components or modules by job",
    },
    Meta {
        id: "speed.n-plus-one",
        sev: Sev::Medium,
        why: "a database or network call inside a loop (N+1 requests)",
        fix: "load everything in one query (IN / join / include) or batch the calls",
    },
    Meta {
        id: "code.effect-loop",
        sev: Sev::Medium,
        why: "useEffect without a dependency list sets state: it runs after every render, often in a loop",
        fix: "add a dependency array, e.g. useEffect(() => {...}, [id])",
    },
    Meta {
        id: "speed.client-page",
        sev: Sev::Low,
        why: "a whole page or layout is a client component, nothing is rendered on the server",
        fix: "keep the page a server component and move 'use client' into the small interactive parts",
    },
    Meta {
        id: "code.backup-file",
        sev: Sev::Low,
        why: "a backup or copy file was left in the project",
        fix: "delete it; git keeps the history",
    },
];

fn meta(id: &str) -> &'static Meta {
    CHECKS.iter().find(|m| m.id == id).expect("facts check id")
}

fn re(p: &str) -> Regex {
    Regex::new(p).unwrap_or_else(|e| panic!("facts regex {p}: {e}"))
}

static FAVICON: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?i)rel\s*=\s*["']?(?:shortcut\s+)?(?:icon|apple-touch-icon)\b|\bicons?\s*:\s*[{\['"]"#));
static OG: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)(?:property|name)\s*=\s*["'](?:og:(?:title|image|description)|twitter:card)|\bopenGraph\s*:"#)
});
static HTML_LANG: LazyLock<Regex> = LazyLock::new(|| re(r#"(?i)<html[^>]*\slang\s*=\s*["']?([a-z]{2})"#));
static IMPRESSUM: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)impressum|imprint|legal[-_ ]notice|/legal\b"));
static PRIVACY: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)datenschutz|privacy"));
static ANIMATION: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"@keyframes\b|\banimation\s*:\s*[a-zA-Z]|\banimate-(?:bounce|pulse|spin|ping|fade|slide|float|marquee|shimmer)|from\s+["'](?:framer-motion|motion/react|gsap|aos)["']|\bwhileInView\b|data-aos=|\bAOS\.init\b"#,
    )
});
static REDUCED: LazyLock<Regex> =
    LazyLock::new(|| re(r"prefers-reduced-motion|useReducedMotion|\bmotion-safe:|\bmotion-reduce:|reducedMotion"));
static COPYRIGHT: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)(?:©|&copy;|\(c\)|copyright)\s*(?:20\d\d\s*[-–]\s*)?(20\d\d)\b"));
static DYNAMIC_YEAR: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"getFullYear\(\)|\{\s*(?:year|currentYear|new Date)|date\(\s*['"]Y['"]|\.year\b|Date\.now|year\s*=|\{\{\s*year"#,
    )
});
static IMPORT: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?s)import\s*(?:type\s*)?(?:\{([^}]*)\}|[\w$*\s,]+)\s*from\s*["']([^"']+)["']"#));
static ICON_LINK: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)fonts\.googleapis\.com/(?:icon|css2)\?family=material\+(?:icons|symbols)|font-?awesome|bootstrap-icons|remixicon|boxicons|ionicons",
    )
});
static BRAND: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:Fa|Si|Bi|Ri|Io5?|Ai|Bs|Tb|Pi|Lu)?(?:Brand)?(?:Github|Git|Gitlab|Bitbucket|Twitter|XTwitter|X|Linkedin|LinkedinIn|Instagram|Discord|Youtube|Tiktok|Facebook|FacebookF|Google|Apple|Reddit|Twitch|Whatsapp|Telegram|Spotify|Stripe|Paypal|Npm|Docker|Aws|Figma|Slack|Medium|Dev|Dribbble|Behance|Mastodon|Threads|Snapchat|Pinterest|Vercel|Netlify|Rust|Python|Js|Node|NodeJs|React|Vuejs|Angular|Windows|Android|Steam|Patreon|Kickstarter|Bluesky)(?:Square|Alt|Circle|Fill|Outline)?$",
    )
});
static LOOP_JS: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*(?:for\s*(?:await\s*)?\(|while\s*\(|.*\.(?:forEach|map|flatMap)\(\s*async\b)"));
static LOOP_PY: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(?:async\s+)?for\s+[\w, ()]+\s+in\s+.+:\s*(?:#.*)?$"));
static CALL_JS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\bawait\s+(?:(?:prisma|db|tx|supabase|knex|sql|pool|client|conn|connection|mongoose|redis|drizzle|fetch|axios|ky|got)\b|[\w.$\[\]]+\.(?:find(?:Unique|First|Many|One|ById|OneAndUpdate)?|create|update|upsert|delete|query|execute|from|select|insert|aggregate|count|get|post|rpc)\s*\()",
    )
});
static CALL_PY: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\.objects\.(?:get|filter|create|exclude)\(|\bsession\.(?:query|get|execute)\(|\bcursor\.execute\(|\bconn(?:ection)?\.execute\(|\brequests\.(?:get|post|put)\(|\bhttpx\.(?:get|post)\(|\bawait\s+[\w.]+\.(?:fetch\w*|execute|get|find_one|find)\(",
    )
});
static SET_STATE: LazyLock<Regex> = LazyLock::new(|| re(r"\bset[A-Z]\w*\("));
static PROMISE_ALL: LazyLock<Regex> = LazyLock::new(|| re(r"Promise\.(?:all|allSettled)\("));

pub fn year_now() -> i64 {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    yoe + era * 400 + i64::from(mp >= 10)
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].bytes().filter(|b| *b == b'\n').count() + 1
}

const ICON_SETS: &[(&str, &str)] = &[
    ("lucide", "lucide"),
    ("@heroicons/", "heroicons"),
    ("@fortawesome/free-brands", ""),
    ("@fortawesome/", "fontawesome"),
    ("@tabler/icons", "tabler"),
    ("@phosphor-icons/", "phosphor"),
    ("phosphor-react", "phosphor"),
    ("@radix-ui/react-icons", "radix"),
    ("@mui/icons-material", "material"),
    ("react-feather", "feather"),
    ("feather-icons", "feather"),
    ("bootstrap-icons", "bootstrap-icons"),
    ("react-bootstrap-icons", "bootstrap-icons"),
    ("@iconify", "iconify"),
    ("ionicons", "ionicons"),
];
const REACT_ICONS: &[(&str, &str)] = &[
    ("fa", "fontawesome"),
    ("fa6", "fontawesome"),
    ("hi", "heroicons"),
    ("hi2", "heroicons"),
    ("fi", "feather"),
    ("lu", "lucide"),
    ("md", "material"),
    ("bs", "bootstrap-icons"),
    ("tb", "tabler"),
    ("pi", "phosphor"),
    ("ri", "remixicon"),
    ("io", "ionicons"),
    ("io5", "ionicons"),
    ("rx", "radix"),
];

fn brands_only(names: &str) -> bool {
    let list: Vec<&str> =
        names.split(',').filter_map(|p| p.split_whitespace().next()).filter(|p| !p.is_empty()).collect();
    !list.is_empty() && list.iter().all(|p| BRAND.is_match(p))
}

fn icon_family(source: &str, names: Option<&str>) -> Option<String> {
    let s = source.to_lowercase();
    if let Some(rest) = s.strip_prefix("react-icons/") {
        if rest == "si" || names.is_some_and(brands_only) {
            return None;
        }
        let known = REACT_ICONS.iter().find(|(k, _)| *k == rest).map(|(_, f)| f.to_string());
        return Some(known.unwrap_or_else(|| format!("react-icons/{rest}")));
    }
    ICON_SETS.iter().find(|(p, _)| s.starts_with(p)).filter(|(_, f)| !f.is_empty()).map(|(_, f)| f.to_string())
}

fn link_family(found: &str) -> &'static str {
    let low = found.to_lowercase();
    if low.contains("material") {
        "material"
    } else if low.contains("awesome") {
        "fontawesome"
    } else if low.contains("bootstrap") {
        "bootstrap-icons"
    } else if low.contains("remix") {
        "remixicon"
    } else if low.contains("boxicons") {
        "boxicons"
    } else {
        "ionicons"
    }
}

const PAGE_ENDS: &[&str] =
    &["pages/index.tsx", "pages/index.jsx", "pages/index.astro", "pages/index.vue", "routes/+page.svelte"];

fn is_page(low: &str, file: &str, stem: &str, in_app: bool) -> bool {
    matches!(file, "index.html" | "index.php" | "app.vue")
        || (in_app && matches!(stem, "page" | "layout"))
        || PAGE_ENDS.iter().any(|e| low.ends_with(e))
}

#[derive(Default)]
pub struct Facts {
    web: bool,
    site: bool,
    page: Option<String>,
    favicon: bool,
    og: bool,
    robots: bool,
    sitemap: bool,
    de_pages: usize,
    en_pages: usize,
    impressum: bool,
    privacy: bool,
    animation: Option<(String, usize)>,
    animations: usize,
    reduced: bool,
    years: Vec<(i64, String, usize)>,
    icons: BTreeSet<String>,
}

impl Facts {
    pub fn name(&mut self, name: &str, test: bool) {
        if test {
            return;
        }
        let (low, file) = files::lower_name(name);
        let stem = file.split('.').next().unwrap_or("");
        let in_app = low.starts_with("app/") || low.starts_with("src/app/") || low.contains("/app/");
        if is_page(&low, &file, stem, in_app) {
            self.site = true;
            let root_page = low == "index.html" || low.ends_with("app/layout.tsx") || low.ends_with("app/layout.jsx");
            if self.page.is_none() || root_page {
                self.page = Some(name.to_string());
            }
        }
        if stem == "favicon" || stem == "apple-touch-icon" || (in_app && (stem == "icon" || stem == "apple-icon")) {
            self.favicon = true;
        }
        if stem == "opengraph-image" || stem == "twitter-image" || stem == "og-image" || stem == "og" {
            self.og = true;
        }
        if file == "robots.txt" || (in_app && stem == "robots") {
            self.robots = true;
        }
        if stem.starts_with("sitemap") {
            self.sitemap = true;
        }
        if IMPRESSUM.is_match(&low) {
            self.impressum = true;
        }
        if PRIVACY.is_match(&low) {
            self.privacy = true;
        }
    }

    pub fn see(&mut self, name: &str, text: &str, mask: u32, lang: Option<&str>, test: bool) {
        if test || mask & (MARKUP | CODE | CSS) == 0 {
            if name.ends_with("package.json") && (text.contains("next-sitemap") || text.contains("@astrojs/sitemap")) {
                self.sitemap = true;
            }
            return;
        }
        if mask & MARKUP != 0 {
            self.web = true;
            let lang = HTML_LANG.captures(text).map(|c| c[1].to_lowercase()).or(lang.map(str::to_string));
            match lang.as_deref() {
                Some("de") => self.de_pages += 1,
                Some("en") => self.en_pages += 1,
                _ => {}
            }
        }
        self.favicon |= FAVICON.is_match(text);
        self.og |= OG.is_match(text);
        if mask & MARKUP != 0 {
            self.impressum |= IMPRESSUM.is_match(text);
            self.privacy |= PRIVACY.is_match(text);
        }
        self.reduced |= REDUCED.is_match(text);
        let moves: Vec<usize> = ANIMATION.find_iter(text).map(|m| m.start()).collect();
        if let Some(first) = moves.first()
            && self.animation.is_none()
        {
            self.animation = Some((name.to_string(), line_of(text, *first)));
        }
        self.animations += moves.len();
        if mask & MARKUP != 0 && !DYNAMIC_YEAR.is_match(text) {
            for c in COPYRIGHT.captures_iter(text) {
                if let (Some(all), Ok(year)) = (c.get(0), c[1].parse::<i64>()) {
                    self.years.push((year, name.to_string(), line_of(text, all.start())));
                }
            }
        }
        for c in IMPORT.captures_iter(text) {
            if let Some(family) = icon_family(&c[2], c.get(1).map(|m| m.as_str())) {
                self.icons.insert(family);
            }
        }
        for m in ICON_LINK.find_iter(text) {
            if mask & MARKUP != 0 || mask & CSS != 0 {
                self.icons.insert(link_family(m.as_str()).into());
            }
        }
    }

    pub fn finish(&self, tags: u32) -> Vec<Hit> {
        let mut out = Vec::new();
        let web = self.web || files::web_project(tags);
        if !web {
            return out;
        }
        let page = self.page.clone().unwrap_or_else(|| SITE.into());
        if self.site {
            if !self.favicon {
                out.push(meta("launch.no-favicon").hit(&page, 0));
            }
            if !self.og {
                out.push(meta("launch.no-og").hit(&page, 0));
            }
            if !self.robots {
                out.push(meta("launch.no-robots").hit(SITE, 0));
            }
            if !self.sitemap {
                out.push(meta("launch.no-sitemap").hit(SITE, 0));
            }
            if self.de_pages > 0 && self.de_pages >= self.en_pages {
                if !self.impressum {
                    out.push(meta("launch.no-impressum.de").hit(&page, 0));
                }
                if !self.privacy {
                    out.push(meta("launch.no-privacy.de").hit(&page, 0));
                }
            }
        }
        if let Some((year, file, line)) = self.years.iter().max_by_key(|(y, _, _)| *y)
            && *year < year_now() - 1
        {
            out.push(meta("launch.stale-year").hit(file, *line).more(format!("© {year}")));
        }
        if let Some((file, line)) = &self.animation
            && self.animations >= 3
            && !self.reduced
        {
            out.push(meta("look.no-reduced-motion").hit(file, *line).more(format!("{} animations", self.animations)));
        }
        if self.icons.len() >= 2 {
            let list: Vec<&str> = self.icons.iter().map(String::as_str).collect();
            out.push(meta("look.icon-mix").hit(SITE, 0).more(list.join(", ")));
        }
        out
    }
}

pub fn combos(hits: &[Hit]) -> Vec<Hit> {
    let first =
        |ids: &[&str]| hits.iter().find(|h| ids.iter().any(|i| h.rule == *i || h.rule.starts_with(&format!("{i}."))));
    let mut out = Vec::new();
    let purple = first(&["look.purple-gradient", "look.purple-gradient-css", "look.ai-purple", "look.ai-purple-hex"]);
    let shine = first(&["look.gradient-text", "look.gradient-text-css", "look.neon-glow", "look.glow-css"]);
    if let (Some(p), Some(_)) = (purple, shine) {
        out.push(meta("look.combo-ai-default").hit(&p.file, p.line));
    }
    let hero = first(&["look.center-everything"]);
    if let (Some(h), Some(_), Some(_)) = (hero, first(&["look.three-cards"]), first(&["words.cta-generic"])) {
        out.push(meta("look.combo-template").hit(&h.file, h.line));
    }
    if let (Some(c), Some(_)) = (first(&["look.cream-default"]), first(&["look.ai-serif"])) {
        out.push(meta("look.combo-editorial").hit(&c.file, c.line));
    }
    out
}

fn giant(name: &str, text: &str, mask: u32) -> Option<Hit> {
    let low = name.to_lowercase();
    if GENERATED.iter().any(|g| low.contains(g)) || mask & (MARKUP | CODE) == 0 {
        return None;
    }
    let lines = text.lines().count();
    let limit = if mask & MARKUP != 0 { GIANT_MARKUP } else { GIANT_CODE };
    (lines > limit).then(|| meta("code.giant-file").hit(name, 0).more(format!("{lines} lines")))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn n_plus_one(name: &str, text: &str) -> Option<Hit> {
    let python = name.ends_with(".py");
    let (head, call) = if python { (&*LOOP_PY, &*CALL_PY) } else { (&*LOOP_JS, &*CALL_JS) };
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if !head.is_match(line) || files::is_test(name) {
            continue;
        }
        let base = indent(line);
        let inline = !python && call.is_match(line) && line.contains("=>");
        let inside = lines[i + 1..]
            .iter()
            .take(LOOP_REACH)
            .take_while(|l| {
                l.trim().is_empty() || indent(l) > base || l.trim_start().starts_with(['}', ')']) && indent(l) > base
            })
            .any(|l| call.is_match(l));
        if inline || inside {
            let parallel = lines[i.saturating_sub(2)..=i].iter().any(|l| PROMISE_ALL.is_match(l));
            let hit = meta("speed.n-plus-one").hit(name, i + 1);
            return Some(if parallel { hit.sev(Sev::Low).more("in parallel, still one call per item") } else { hit });
        }
    }
    None
}

fn closing(text: &str, open: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let (mut depth, mut commas, mut quote) = (0i32, 0usize, None::<u8>);
    let mut i = open;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' | b'`' => quote = Some(b),
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some((i, commas));
                    }
                }
                b',' if depth == 1 => commas += 1,
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn effect_loop(name: &str, text: &str) -> Option<Hit> {
    for (at, _) in text.match_indices("useEffect(") {
        let open = at + "useEffect".len();
        let Some((end, commas)) = closing(text, open) else { continue };
        let body = &text[open..end];
        let trailing = body.trim_end().ends_with(',');
        if (commas == 0 || (commas == 1 && trailing)) && SET_STATE.is_match(body) {
            return Some(meta("code.effect-loop").hit(name, line_of(text, at)));
        }
    }
    None
}

fn client_page(name: &str, text: &str, tags: u32) -> Option<Hit> {
    if tags & tag("next") == 0 {
        return None;
    }
    let (low, file) = files::lower_name(name);
    let stem = file.split('.').next().unwrap_or("");
    let in_app = low.starts_with("app/") || low.starts_with("src/app/");
    if !in_app || !matches!(stem, "page" | "layout") {
        return None;
    }
    let top: String = text.lines().take(5).collect::<Vec<_>>().join("\n");
    if !(top.contains("\"use client\"") || top.contains("'use client'")) {
        return None;
    }
    let root =
        matches!(low.as_str(), "app/layout.tsx" | "app/layout.jsx" | "src/app/layout.tsx" | "src/app/layout.jsx");
    let hit = meta("speed.client-page").hit(name, 1);
    Some(if root { hit.sev(Sev::Medium).more("the root layout makes the whole app client-side") } else { hit })
}

pub fn per_file(name: &str, text: &str, mask: u32, tags: u32) -> Vec<Hit> {
    let mut out = Vec::new();
    out.extend(giant(name, text, mask));
    if mask & CODE != 0 {
        out.extend(n_plus_one(name, text));
        if text.contains("useEffect(") {
            out.extend(effect_loop(name, text));
        }
        out.extend(client_page(name, text, tags));
    }
    out
}

pub fn served(name: &str) -> bool {
    let low = name.replace('\\', "/").to_lowercase();
    !low.contains('/') || SERVED.iter().any(|s| low.starts_with(s) || low.contains(&format!("/{s}")))
}

pub fn by_name(name: &str) -> Vec<Hit> {
    let (low, file) = files::lower_name(name);
    let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
    let backup = [".bak", ".old", ".orig", ".tmp", ".swp", "~"].iter().any(|e| file.ends_with(e))
        || [" copy", " - copy", " - kopie", "-old", "_old", "-backup", "_backup", ".backup", " (1)", " (2)", "-copy"]
            .iter()
            .any(|m| stem.ends_with(m));
    if !backup {
        return Vec::new();
    }
    let hit = meta("code.backup-file").hit(name, 0);
    let public = low.starts_with("public/") || low.starts_with("static/") || low.contains("/public/");
    vec![if public { hit.sev(Sev::Medium).more("it is public, anyone can download it") } else { hit }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::slop::rules::{CLIENT, HTML};

    #[test]
    fn a_bare_german_site_misses_legal_pages_and_icons() {
        let mut f = Facts::default();
        let html = "<html lang=\"de\"><body><h1>Willkommen</h1><footer>© 2022 Firma</footer>\
                    <style>@keyframes a{} .x{animation: a 1s} .y{animation: a 2s}</style></body></html>";
        f.name("index.html", false);
        f.see("index.html", html, MARKUP | HTML, Some("de"), false);
        let ids: Vec<String> = f.finish(0).into_iter().map(|h| h.rule).collect();
        for want in [
            "launch.no-favicon",
            "launch.no-og",
            "launch.no-robots",
            "launch.no-impressum.de",
            "launch.no-privacy.de",
            "launch.stale-year",
            "look.no-reduced-motion",
        ] {
            assert!(ids.iter().any(|i| i == want), "missing {want} in {ids:?}");
        }
        let mut g = Facts::default();
        let good = "<html lang=\"de\"><head><link rel=\"icon\" href=\"/f.svg\"><meta property=\"og:image\" content=\"x\">\
                    </head><footer><a href=\"/impressum\">Impressum</a> <a href=\"/datenschutz\">Datenschutz</a>\
                    © <span id=y></span><script>y.textContent=new Date().getFullYear()</script></footer></html>";
        for n in ["index.html", "robots.txt", "sitemap.xml"] {
            g.name(n, false);
        }
        g.see("index.html", good, MARKUP | HTML, Some("de"), false);
        assert!(g.finish(0).is_empty(), "{:?}", g.finish(0).iter().map(|h| &h.rule).collect::<Vec<_>>());
    }

    #[test]
    fn code_checks_find_loops_effects_and_backups() {
        let js = "async function load(ids) {\n  for (const id of ids) {\n    const u = await prisma.user.findUnique({ where: { id } })\n  }\n}\n";
        assert_eq!(per_file("api/a.ts", js, CODE, 0)[0].at(), "api/a.ts:2");
        let ok = "const users = await prisma.user.findMany({ where: { id: { in: ids } } })\nfor (const u of users) {\n  console.log(u)\n}\n";
        assert!(per_file("api/b.ts", ok, CODE, 0).is_empty());
        let par = "const all = await Promise.all(\n  ids.map(async (id) => {\n    return await db.get(id)\n  }))\n";
        assert_eq!(per_file("api/c.ts", par, CODE, 0)[0].sev, Sev::Low);
        let fx =
            "export function A() {\n  const [n, setN] = useState(0)\n  useEffect(() => {\n    setN(n + 1)\n  })\n}\n";
        assert_eq!(per_file("a.tsx", fx, CODE | CLIENT, 0)[0].rule, "code.effect-loop");
        let fine = "useEffect(() => { setN(1) }, [])\n";
        assert!(per_file("b.tsx", fine, CODE | CLIENT, 0).is_empty());
        let py = "for user in users:\n    orders = Order.objects.filter(user=user)\n";
        assert_eq!(per_file("app/views.py", py, CODE, 0)[0].rule, "speed.n-plus-one");
        assert_eq!(by_name("public/config.js.bak")[0].sev, Sev::Medium);
        assert_eq!(by_name("src/Hero copy.tsx")[0].rule, "code.backup-file");
        assert!(by_name("src/hero.tsx").is_empty() && by_name("docs/bold.md").is_empty());
        let page = "'use client'\nexport default function Page() {}\n";
        assert_eq!(per_file("app/layout.tsx", page, CODE | MARKUP, tag("next"))[0].sev, Sev::Medium);
    }

    #[test]
    fn icon_mix_ignores_brand_only_imports_and_combos_need_both_halves() {
        let mut f = Facts::default();
        f.see(
            "a.tsx",
            "import { Menu } from \"lucide-react\"\nimport { FaGithub } from \"react-icons/fa\"\n",
            CODE | MARKUP,
            None,
            false,
        );
        assert!(f.icons.len() == 1, "{:?}", f.icons);
        f.see("b.tsx", "import { HiHome } from 'react-icons/hi'\n", CODE | MARKUP, None, false);
        assert_eq!(f.icons.len(), 2);
        let hit = |id: &str| Hit::new(Sev::Medium, id, "a.css", 3, "", "");
        assert!(combos(&[hit("look.purple-gradient-css")]).is_empty());
        let both = combos(&[hit("look.purple-gradient-css"), hit("look.glow-css")]);
        assert_eq!((both[0].rule.as_str(), both[0].at()), ("look.combo-ai-default", "a.css:3".to_string()));
        assert!(year_now() >= 2026);
    }
}
