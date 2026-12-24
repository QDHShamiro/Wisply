//! The guides on a library's own site, found through its `llms.txt`: a list of pages made for programs.

use std::sync::LazyLock;
use std::thread;

use regex::Regex;

use super::super::web;
use super::pack::Files;
use super::parts::Part;

/// So many sites are asked, and so many pages read.
const SITES: usize = 2;
const PAGES: usize = 2;
/// Pages about every project, never about one library.
const COMMON: &[&str] = &[
    "github.com",
    "gitlab.com",
    "npmjs.com",
    "docs.rs",
    "crates.io",
    "pypi.org",
    "bitbucket.org",
    "readthedocs.org",
    "codeberg.org",
    "pkg.go.dev",
];

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[([^\]\n]+)\]\((https?://[^)\s]+|/[^)\s]*)\)(?::?[ \t]*([^\n]*))?").expect("pattern")
});

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub text: String,
    pub sites: Vec<String>,
}

/// What a package says about itself in its own manifest.
pub fn about(files: &Files) -> About {
    let mut out = About::default();
    let mut site = |url: &str| {
        let url = url.trim().trim_end_matches('/').to_string();
        let host = host(&url);
        if url.starts_with("https://")
            && !COMMON.iter().any(|c| host == *c || host == format!("www.{c}"))
            && !out.sites.contains(&url)
        {
            out.sites.push(url);
        }
    };
    let mut text = String::new();
    for (path, body) in files {
        match path.as_str() {
            "package.json" => {
                let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
                site(v["homepage"].as_str().unwrap_or(""));
                text = v["description"].as_str().unwrap_or("").into();
            }
            "Cargo.toml" => {
                let v: toml::Value = toml::from_str(body).unwrap_or(toml::Value::Boolean(false));
                let of = |k: &str| v.get("package").and_then(|p| p.get(k)).and_then(toml::Value::as_str).unwrap_or("");
                site(of("documentation"));
                site(of("homepage"));
                text = of("description").into();
            }
            p if p.ends_with("METADATA") => {
                for line in body.split("\n\n").next().unwrap_or("").lines() {
                    if let Some(s) = line.strip_prefix("Summary: ") {
                        text = s.into();
                    } else if let Some(url) = line.strip_prefix("Home-page: ") {
                        site(url);
                    } else if let Some((label, url)) =
                        line.strip_prefix("Project-URL: ").and_then(|l| l.split_once(", "))
                        && ["doc", "home"].iter().any(|w| label.to_lowercase().contains(w))
                    {
                        site(url);
                    }
                }
            }
            _ => {}
        }
    }
    out.text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    out
}

fn host(url: &str) -> String {
    url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("").to_lowercase()
}

/// Where the list may be: beside the page the package names, and at the top of its site.
fn lists(site: &str) -> Vec<String> {
    let top = format!("https://{}/llms.txt", host(site));
    let page = site.split(['?', '#']).next().unwrap_or(site).trim_end_matches('/');
    let beside = format!("{page}/llms.txt");
    if beside == top { vec![top] } else { vec![beside, top] }
}

/// The pages that fit the question, as parts, and the site they are from.
pub fn read(sites: &[String], question: &str) -> (Vec<Part>, String) {
    let asked: Vec<(String, String)> = thread::scope(|s| {
        let jobs: Vec<_> = sites
            .iter()
            .take(SITES)
            .flat_map(|site| lists(site))
            .map(|url| s.spawn(move || web::fetch_page(&url).ok().map(|p| (host(&url), p.text))))
            .collect();
        jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect()
    });
    for (host, list) in asked {
        let pages = fitting(&host, &list, question);
        if pages.is_empty() {
            continue;
        }
        let parts: Vec<Part> = thread::scope(|s| {
            let jobs: Vec<_> = pages
                .iter()
                .map(|(title, url)| s.spawn(move || web::fetch_page(url).ok().map(|p| page(title, url, &p.text))))
                .collect();
            jobs.into_iter().filter_map(|j| j.join().ok().flatten()).flatten().collect()
        });
        if !parts.is_empty() {
            return (parts, host);
        }
    }
    (Vec::new(), String::new())
}

fn page(title: &str, url: &str, text: &str) -> Vec<Part> {
    web::chapters(text)
        .into_iter()
        .map(|(head, text)| {
            let name = if head.is_empty() || head == title { title.to_string() } else { format!("{title}: {head}") };
            Part { place: url.into(), name, text }
        })
        .collect()
}

/// The best links of a list, only to the site itself: a list may not send this program elsewhere.
fn fitting(home: &str, list: &str, question: &str) -> Vec<(String, String)> {
    let links: Vec<(String, String, String)> = LINK
        .captures_iter(list)
        .map(|c| {
            let url = if c[2].starts_with('/') { format!("https://{home}{}", &c[2]) } else { c[2].to_string() };
            (c[1].to_string(), url, c.get(3).map_or(String::new(), |m| m.as_str().to_string()))
        })
        .filter(|(_, url, _)| {
            let to = host(url);
            url.starts_with("https://")
                && (to == home || to.ends_with(&format!(".{}", home.trim_start_matches("www."))))
        })
        .collect();
    let texts = links
        .iter()
        .map(|(title, url, about)| {
            let path = url.splitn(4, '/').nth(3).unwrap_or("").replace(['/', '-', '_', '.'], " ");
            (format!("{title} {title} {path}"), about.clone())
        })
        .collect();
    let (scores, _) = web::rank_parts(texts, question);
    let mut order: Vec<usize> = (0..links.len()).filter(|&i| scores[i] > 0.0).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    order.into_iter().take(PAGES).map(|i| (links[i].0.clone(), links[i].1.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_names_the_site() {
        let npm = r#"{"description":"State","homepage":"https://zustand.docs.pmnd.rs/"}"#;
        let a = about(&vec![("package.json".into(), npm.into())]);
        assert_eq!((a.text.as_str(), a.sites.as_slice()), ("State", &["https://zustand.docs.pmnd.rs".to_string()][..]));
        let py = "Name: x\nSummary: Tables\nHome-page: https://github.com/x/x\nProject-URL: Documentation, https://x.dev/docs\nProject-URL: Source, https://x.dev/src\n\nlong";
        let a = about(&vec![("x-1.dist-info/METADATA".into(), py.into())]);
        assert_eq!((a.text.as_str(), a.sites.as_slice()), ("Tables", &["https://x.dev/docs".to_string()][..]));
        let rust =
            "[package]\nname = \"x\"\ndescription = \"\"\"Two\nlines\"\"\"\ndocumentation = \"https://docs.rs/x\"\n";
        assert_eq!(about(&vec![("Cargo.toml".into(), rust.into())]), About { text: "Two lines".into(), sites: vec![] });
    }

    #[test]
    fn only_fitting_pages_of_the_same_site_are_read() {
        let list = "# Lib\n- [Forms](https://lib.dev/docs/forms.md): inputs and validation\n- [Routing](/docs/routing): paths\n- [Forms away](https://evil.example/forms): forms\n- [Local](http://127.0.0.1/forms): forms\n";
        assert_eq!(
            fitting("lib.dev", list, "validate a form"),
            [("Forms".into(), "https://lib.dev/docs/forms.md".into())]
        );
        assert_eq!(
            fitting("lib.dev", list, "routing paths"),
            [("Routing".into(), "https://lib.dev/docs/routing".into())]
        );
        assert!(fitting("lib.dev", list, "database").is_empty());
        assert_eq!(lists("https://lib.dev/docs/"), ["https://lib.dev/docs/llms.txt", "https://lib.dev/llms.txt"]);
        assert_eq!(lists("https://lib.dev"), ["https://lib.dev/llms.txt"]);
    }
}
