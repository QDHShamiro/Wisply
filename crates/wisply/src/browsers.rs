type List = &'static [&'static str];

pub struct Browser {
    pub name: &'static str,
    pub page: &'static str,
    pub exes: List,
    pub hosts: List,
    marks: &'static [(&'static str, &'static str)],
}

const fn os(windows: List, macos: List, linux: List) -> List {
    if cfg!(windows) {
        windows
    } else if cfg!(target_os = "macos") {
        macos
    } else {
        linux
    }
}

const BUILTIN_ORDER: &[&str] = &[
    "brave",
    "chrome",
    "edge",
    "vivaldi",
    "opera",
    "opera-gx",
    "arc",
    "yandex",
    "chromium",
    "thorium",
    "supermium",
    "comet",
    "whale",
    "iron",
    "epic",
    "slimjet",
    "maxthon",
    "chrome-beta",
    "chrome-canary",
    "edge-beta",
    "edge-dev",
    "brave-beta",
    "brave-nightly",
    "firefox",
    "librewolf",
    "zen",
    "floorp",
    "waterfox",
    "firefox-dev",
    "firefox-nightly",
];
const PLAIN: &[&str] = &["", "browser", "chrome", "chromium", "firefox"];
const WRAPPERS: &[&str] = &["cmd", "conhost", "sh", "bash", "wisply", "wisply-full"];
const DEFAULT_PAGE: &str = "chrome://extensions/";
/// Firefox and its forks load an unpacked add-on here ("Load Temporary Add-on").
pub const GECKO_PAGE: &str = "about:debugging#/runtime/this-firefox";
/// Safari takes no extension from Wisply. What it wants instead, one time.
pub const SAFARI_ONCE: &str = "once in Safari: Settings > Advanced > \"Show features for web developers\", then Settings > \
     Developer > \"Allow JavaScript from Apple Events\"; macOS asks once whether Wisply may control Safari";

const BUILTIN: &[Browser] = &[
    Browser {
        name: "brave-beta",
        page: "brave://extensions/",
        exes: os(
            &[r"BraveSoftware\Brave-Browser-Beta\Application\brave.exe"],
            &["/Applications/Brave Browser Beta.app/Contents/MacOS/Brave Browser Beta"],
            &["brave-browser-beta"],
        ),
        hosts: os(
            &[r"Software\BraveSoftware\Brave-Browser-Beta"],
            &["BraveSoftware/Brave-Browser-Beta"],
            &["BraveSoftware/Brave-Browser-Beta"],
        ),
        marks: &[("brave", "brave-browser-beta"), ("brave", "brave browser beta"), ("brave-browser-beta", "")],
    },
    Browser {
        name: "brave-nightly",
        page: "brave://extensions/",
        exes: os(
            &[r"BraveSoftware\Brave-Browser-Nightly\Application\brave.exe"],
            &["/Applications/Brave Browser Nightly.app/Contents/MacOS/Brave Browser Nightly"],
            &["brave-browser-nightly"],
        ),
        hosts: os(
            &[r"Software\BraveSoftware\Brave-Browser-Nightly"],
            &["BraveSoftware/Brave-Browser-Nightly"],
            &["BraveSoftware/Brave-Browser-Nightly"],
        ),
        marks: &[("brave", "brave-browser-nightly"), ("brave", "brave browser nightly"), ("brave-browser-nightly", "")],
    },
    Browser {
        name: "edge-beta",
        page: "edge://extensions/",
        exes: os(
            &[r"Microsoft\Edge Beta\Application\msedge.exe"],
            &["/Applications/Microsoft Edge Beta.app/Contents/MacOS/Microsoft Edge Beta"],
            &["microsoft-edge-beta"],
        ),
        hosts: os(&[r"Software\Microsoft\Edge"], &["Microsoft Edge Beta"], &["microsoft-edge-beta"]),
        marks: &[("msedge", "edge beta"), ("microsoft edge beta", ""), ("microsoft-edge-beta", "")],
    },
    Browser {
        name: "edge-dev",
        page: "edge://extensions/",
        exes: os(
            &[r"Microsoft\Edge Dev\Application\msedge.exe"],
            &["/Applications/Microsoft Edge Dev.app/Contents/MacOS/Microsoft Edge Dev"],
            &["microsoft-edge-dev"],
        ),
        hosts: os(&[r"Software\Microsoft\Edge"], &["Microsoft Edge Dev"], &["microsoft-edge-dev"]),
        marks: &[("msedge", "edge dev"), ("microsoft edge dev", ""), ("microsoft-edge-dev", "")],
    },
    Browser {
        name: "chrome-beta",
        page: DEFAULT_PAGE,
        exes: os(
            &[r"Google\Chrome Beta\Application\chrome.exe"],
            &["/Applications/Google Chrome Beta.app/Contents/MacOS/Google Chrome Beta"],
            &["google-chrome-beta"],
        ),
        hosts: os(&[r"Software\Google\Chrome"], &["Google/Chrome Beta"], &["google-chrome-beta"]),
        marks: &[("chrome", "chrome beta"), ("google chrome beta", ""), ("google-chrome-beta", "")],
    },
    Browser {
        name: "chrome-canary",
        page: DEFAULT_PAGE,
        exes: os(
            &[r"Google\Chrome SxS\Application\chrome.exe"],
            &["/Applications/Google Chrome Canary.app/Contents/MacOS/Google Chrome Canary"],
            &[],
        ),
        hosts: os(&[r"Software\Google\Chrome"], &["Google/Chrome Canary"], &[]),
        marks: &[("chrome", "chrome sxs"), ("google chrome canary", "")],
    },
    Browser {
        name: "thorium",
        page: DEFAULT_PAGE,
        exes: os(
            &[r"Thorium\Application\thorium.exe"],
            &["/Applications/Thorium.app/Contents/MacOS/Thorium"],
            &["thorium-browser", "thorium"],
        ),
        hosts: os(
            &[r"Software\Chromium", r"Software\Google\Chrome"],
            &["Thorium", "Chromium"],
            &["thorium", "chromium"],
        ),
        marks: &[("thorium", ""), ("thorium-browser", "")],
    },
    Browser {
        name: "supermium",
        page: DEFAULT_PAGE,
        exes: os(&[r"Supermium\Application\chrome.exe"], &[], &[]),
        hosts: os(&[r"Software\Chromium", r"Software\Google\Chrome"], &[], &[]),
        marks: &[("chrome", "supermium"), ("supermium", "")],
    },
    Browser {
        name: "comet",
        page: DEFAULT_PAGE,
        exes: os(&[r"Perplexity\Comet\Application\comet.exe"], &["/Applications/Comet.app/Contents/MacOS/Comet"], &[]),
        hosts: os(&[r"Software\Chromium", r"Software\Google\Chrome"], &["Comet", "Chromium"], &[]),
        marks: &[("comet", "")],
    },
    Browser {
        name: "whale",
        page: "whale://extensions/",
        exes: os(
            &[r"Naver\Naver Whale\Application\whale.exe"],
            &["/Applications/Whale.app/Contents/MacOS/Whale"],
            &["naver-whale-stable", "whale"],
        ),
        hosts: os(&[r"Software\Naver\Whale", r"Software\Google\Chrome"], &["Naver/Whale"], &["naver-whale"]),
        marks: &[("whale", ""), ("naver-whale-stable", "")],
    },
    Browser {
        name: "iron",
        page: DEFAULT_PAGE,
        exes: os(&[r"SRWare Iron\iron.exe", r"SRWare Iron (64-Bit)\iron.exe"], &[], &["iron"]),
        hosts: os(&[r"Software\Chromium", r"Software\Google\Chrome"], &[], &["chromium"]),
        marks: &[("iron", "")],
    },
    Browser {
        name: "epic",
        page: DEFAULT_PAGE,
        exes: os(&[r"Epic Privacy Browser\Application\epic.exe"], &["/Applications/Epic.app/Contents/MacOS/Epic"], &[]),
        hosts: os(&[r"Software\Chromium", r"Software\Google\Chrome"], &["Epic", "Chromium"], &[]),
        marks: &[("epic", "")],
    },
    Browser {
        name: "slimjet",
        page: DEFAULT_PAGE,
        exes: os(&[r"Slimjet\slimjet.exe"], &[], &["slimjet"]),
        hosts: os(&[r"Software\Chromium", r"Software\Google\Chrome"], &[], &["chromium"]),
        marks: &[("slimjet", "")],
    },
    Browser {
        name: "maxthon",
        page: "chrome://extensions/",
        exes: os(&[r"Maxthon\Bin\Maxthon.exe"], &[], &[]),
        hosts: os(&[r"Software\Chromium", r"Software\Google\Chrome"], &[], &[]),
        marks: &[("maxthon", "")],
    },
    Browser {
        name: "brave",
        page: "brave://extensions/",
        exes: os(
            &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
            &["/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"],
            &["brave-browser", "brave"],
        ),
        hosts: os(
            &[r"Software\BraveSoftware\Brave-Browser"],
            &["BraveSoftware/Brave-Browser"],
            &["BraveSoftware/Brave-Browser"],
        ),
        marks: &[("brave", ""), ("brave browser", ""), ("brave-browser", "")],
    },
    Browser {
        name: "edge",
        page: "edge://extensions/",
        exes: os(
            &[r"Microsoft\Edge\Application\msedge.exe"],
            &["/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"],
            &["microsoft-edge", "microsoft-edge-stable"],
        ),
        hosts: os(&[r"Software\Microsoft\Edge"], &["Microsoft Edge"], &["microsoft-edge"]),
        marks: &[("msedge", ""), ("microsoft edge", ""), ("microsoft-edge", ""), ("microsoft-edge-stable", "")],
    },
    Browser {
        name: "vivaldi",
        page: "vivaldi://extensions/",
        exes: os(
            &[r"Vivaldi\Application\vivaldi.exe"],
            &["/Applications/Vivaldi.app/Contents/MacOS/Vivaldi"],
            &["vivaldi", "vivaldi-stable"],
        ),
        hosts: os(&[r"Software\Vivaldi", r"Software\Google\Chrome"], &["Vivaldi"], &["vivaldi"]),
        marks: &[("vivaldi", ""), ("vivaldi-bin", ""), ("vivaldi-stable", "")],
    },
    Browser {
        name: "opera-gx",
        page: "opera://extensions/",
        exes: os(
            &[
                r"Programs\Opera GX\opera.exe",
                r"Opera GX\opera.exe",
                r"Programs\Opera GX\launcher.exe",
                r"Opera GX\launcher.exe",
            ],
            &["/Applications/Opera GX.app/Contents/MacOS/Opera"],
            &[],
        ),
        hosts: os(&[r"Software\Google\Chrome"], &["Google/Chrome", "com.operasoftware.OperaGX"], &[]),
        marks: &[("opera", "opera gx"), ("opera", "operagx"), ("launcher", "opera gx")],
    },
    Browser {
        name: "opera",
        page: "opera://extensions/",
        exes: os(
            &[r"Programs\Opera\opera.exe", r"Opera\opera.exe", r"Programs\Opera\launcher.exe", r"Opera\launcher.exe"],
            &["/Applications/Opera.app/Contents/MacOS/Opera"],
            &["opera", "opera-stable"],
        ),
        hosts: os(
            &[r"Software\Google\Chrome"],
            &["Google/Chrome", "com.operasoftware.Opera"],
            &["google-chrome", "opera"],
        ),
        marks: &[("opera", ""), ("opera-stable", ""), ("launcher", "/opera/")],
    },
    Browser {
        name: "yandex",
        page: "browser://extensions/",
        exes: os(
            &[r"Yandex\YandexBrowser\Application\browser.exe"],
            &["/Applications/Yandex.app/Contents/MacOS/Yandex"],
            &["yandex-browser", "yandex-browser-stable"],
        ),
        hosts: os(
            &[r"Software\Yandex\YandexBrowser", r"Software\Google\Chrome"],
            &["Yandex/YandexBrowser"],
            &["yandex-browser"],
        ),
        marks: &[("browser", "yandex"), ("yandex", ""), ("yandex-browser", ""), ("yandex_browser", "")],
    },
    Browser {
        name: "arc",
        page: DEFAULT_PAGE,
        exes: os(&[], &["/Applications/Arc.app/Contents/MacOS/Arc"], &[]),
        hosts: os(&[r"Software\Google\Chrome"], &["Arc/User Data"], &[]),
        marks: &[("arc", "")],
    },
    Browser {
        name: "chrome-for-testing",
        page: DEFAULT_PAGE,
        exes: &[],
        hosts: os(&[r"Software\Google\Chrome for Testing"], &[], &[]),
        marks: &[("chrome", "chrome for testing"), ("chrome", "chrome-win64"), ("google chrome for testing", "")],
    },
    Browser {
        name: "chromium",
        page: DEFAULT_PAGE,
        exes: os(
            &[r"Chromium\Application\chrome.exe"],
            &["/Applications/Chromium.app/Contents/MacOS/Chromium"],
            &["chromium", "chromium-browser"],
        ),
        hosts: os(&[r"Software\Chromium"], &["Chromium"], &["chromium"]),
        marks: &[("chrome", "/chromium/"), ("chromium", ""), ("chromium-browser", "")],
    },
    Browser {
        name: "chrome",
        page: DEFAULT_PAGE,
        exes: os(
            &[r"Google\Chrome\Application\chrome.exe"],
            &["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"],
            &["google-chrome", "google-chrome-stable"],
        ),
        hosts: os(&[r"Software\Google\Chrome"], &["Google/Chrome"], &["google-chrome"]),
        marks: &[("chrome", ""), ("google chrome", ""), ("google-chrome", ""), ("google-chrome-stable", "")],
    },
    Browser {
        name: "firefox-dev",
        page: GECKO_PAGE,
        exes: os(
            &[r"Firefox Developer Edition\firefox.exe"],
            &["/Applications/Firefox Developer Edition.app/Contents/MacOS/firefox"],
            &["firefox-developer-edition", "firefox-dev"],
        ),
        hosts: os(&[r"Software\Mozilla"], &["Mozilla"], &[".mozilla"]),
        marks: &[("firefox", "developer edition"), ("firefox", "developer-edition"), ("firefox-developer-edition", "")],
    },
    Browser {
        name: "firefox-nightly",
        page: GECKO_PAGE,
        exes: os(
            &[r"Firefox Nightly\firefox.exe"],
            &["/Applications/Firefox Nightly.app/Contents/MacOS/firefox"],
            &["firefox-nightly"],
        ),
        hosts: os(&[r"Software\Mozilla"], &["Mozilla"], &[".mozilla"]),
        marks: &[("firefox", "nightly"), ("firefox-nightly", "")],
    },
    Browser {
        name: "librewolf",
        page: GECKO_PAGE,
        exes: os(
            &[r"LibreWolf\librewolf.exe"],
            &["/Applications/LibreWolf.app/Contents/MacOS/librewolf"],
            &["librewolf"],
        ),
        hosts: os(
            &[r"Software\LibreWolf", r"Software\Mozilla"],
            &["LibreWolf", "Mozilla"],
            &[".librewolf", ".mozilla"],
        ),
        marks: &[("librewolf", "")],
    },
    Browser {
        name: "waterfox",
        page: GECKO_PAGE,
        exes: os(&[r"Waterfox\waterfox.exe"], &["/Applications/Waterfox.app/Contents/MacOS/waterfox"], &["waterfox"]),
        hosts: os(&[r"Software\Waterfox", r"Software\Mozilla"], &["Waterfox", "Mozilla"], &[".waterfox", ".mozilla"]),
        marks: &[("waterfox", "")],
    },
    Browser {
        name: "zen",
        page: GECKO_PAGE,
        exes: os(
            &[r"Zen Browser\zen.exe", r"Zen\zen.exe"],
            &["/Applications/Zen.app/Contents/MacOS/zen", "/Applications/Zen Browser.app/Contents/MacOS/zen"],
            &["zen-browser", "zen"],
        ),
        hosts: os(&[r"Software\Mozilla"], &["Mozilla", "zen"], &[".mozilla", ".zen"]),
        marks: &[("zen", ""), ("zen-bin", ""), ("zen-browser", "")],
    },
    Browser {
        name: "floorp",
        page: GECKO_PAGE,
        exes: os(
            &[r"Ablaze Floorp\floorp.exe", r"Floorp\floorp.exe"],
            &["/Applications/Floorp.app/Contents/MacOS/floorp"],
            &["floorp"],
        ),
        hosts: os(&[r"Software\Mozilla"], &["Mozilla", "Floorp"], &[".mozilla", ".floorp"]),
        marks: &[("floorp", "")],
    },
    Browser {
        name: "firefox",
        page: GECKO_PAGE,
        exes: os(
            &[r"Mozilla Firefox\firefox.exe"],
            &["/Applications/Firefox.app/Contents/MacOS/firefox"],
            &["firefox", "firefox-esr"],
        ),
        hosts: os(&[r"Software\Mozilla"], &["Mozilla"], &[".mozilla"]),
        marks: &[("firefox", ""), ("firefox-esr", "")],
    },
];

struct Table {
    all: Vec<&'static Browser>,
    order: Vec<&'static str>,
}

fn leak(text: &str) -> &'static str {
    Box::leak(text.to_string().into_boxed_str())
}

fn leak_list(items: Vec<String>) -> List {
    Box::leak(items.iter().map(|i| leak(i)).collect::<Vec<_>>().into_boxed_slice())
}

fn strings(v: &toml::Value, key: &str) -> Vec<String> {
    match v.get(key) {
        Some(toml::Value::String(one)) => vec![one.clone()],
        Some(toml::Value::Array(many)) => many.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        _ => Vec::new(),
    }
}

fn user_file() -> std::path::PathBuf {
    let home = std::env::var_os("WISPLY_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .map(std::path::PathBuf::from)
            .unwrap_or_default()
            .join(".wisply")
    });
    home.join("browsers.toml")
}

/// Parses the text of a browsers.toml. Each `[[browser]]` needs a `name` and an `exe`.
/// Optional: `page` (extensions page), `host` (Windows registry keys or macOS/Linux
/// config folders for the native messaging file) and `marks` (words in the program name).
pub fn parse_user(text: &str) -> Result<Vec<Browser>, String> {
    let doc: toml::Value = text.parse().map_err(|e| format!("browsers.toml: {e}"))?;
    let mut out = Vec::new();
    for item in doc.get("browser").and_then(|b| b.as_array()).map(Vec::as_slice).unwrap_or_default() {
        let name =
            item.get("name").and_then(|n| n.as_str()).unwrap_or_default().trim().to_lowercase().replace(' ', "-");
        let exes = strings(item, "exe");
        if name.is_empty() || exes.is_empty() {
            return Err("browsers.toml: every [[browser]] needs name and exe".into());
        }
        let page = item
            .get("page")
            .and_then(|p| p.as_str())
            .filter(|p| p.contains("://") || p.starts_with("about:"))
            .unwrap_or(DEFAULT_PAGE);
        let gecko = page.starts_with("about:");
        let page = if gecko || page.ends_with('/') { leak(page) } else { leak(&format!("{page}/")) };
        let mut hosts = strings(item, "host");
        if hosts.is_empty() {
            hosts = match (cfg!(windows), cfg!(target_os = "macos"), gecko) {
                (true, _, true) => vec![r"Software\Mozilla".to_string()],
                (true, _, false) => vec![r"Software\Google\Chrome".to_string()],
                (false, true, true) => vec!["Mozilla".to_string()],
                (false, false, true) => vec![".mozilla".to_string()],
                _ => Vec::new(),
            };
        }
        let mut marks = strings(item, "marks");
        if marks.is_empty() {
            marks.push(name.clone());
        }
        let marks: Vec<(&'static str, &'static str)> = marks.iter().map(|m| (leak(&m.to_lowercase()), "")).collect();
        out.push(Browser {
            name: leak(&name),
            page,
            exes: leak_list(exes),
            hosts: leak_list(hosts),
            marks: Box::leak(marks.into_boxed_slice()),
        });
    }
    Ok(out)
}

fn table() -> &'static Table {
    static TABLE: std::sync::OnceLock<Table> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut all: Vec<&'static Browser> = Vec::new();
        let mut order: Vec<&'static str> = BUILTIN_ORDER.to_vec();
        let mine = std::fs::read_to_string(user_file()).ok().and_then(|t| parse_user(&t).ok()).unwrap_or_default();
        for b in mine {
            let b: &'static Browser = Box::leak(Box::new(b));
            if let Some(i) = order.iter().position(|n| *n == b.name) {
                order.remove(i);
            }
            order.push(b.name);
            all.push(b);
        }
        for b in BUILTIN {
            if !all.iter().any(|m| m.name == b.name) {
                all.push(b);
            }
        }
        Table { all, order }
    })
}

/// Adds one browser to browsers.toml (what `wisply browser add` does).
pub fn add_user(name: &str, exe: &str, page: Option<&str>) -> Result<std::path::PathBuf, String> {
    add_to(user_file(), name, exe, page)
}

fn add_to(file: std::path::PathBuf, name: &str, exe: &str, page: Option<&str>) -> Result<std::path::PathBuf, String> {
    let name = name.trim().to_lowercase().replace(' ', "-");
    let esc = |t: &str| t.replace('\\', "\\\\").replace('"', "\\\"");
    let mut block = format!("\n[[browser]]\nname = \"{}\"\nexe = \"{}\"\n", esc(&name), esc(exe.trim()));
    if let Some(page) = page {
        block.push_str(&format!("page = \"{}\"\n", esc(page.trim())));
    }
    let old = std::fs::read_to_string(&file).unwrap_or_default();
    parse_user(&format!("{old}{block}"))?;
    if parse_user(&old).unwrap_or_default().iter().any(|b| b.name == name) {
        return Err(format!("{name} is already in {}", file.display()));
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&file, format!("{old}{block}")).map_err(|e| e.to_string())?;
    Ok(file)
}

/// Every known browser: the ones in your browsers.toml first, then the built-in ones.
pub fn all() -> &'static [&'static Browser] {
    &table().all
}

/// Names in the order Wisply tries them.
pub fn order() -> &'static [&'static str] {
    &table().order
}

pub fn get(name: &str) -> Option<&'static Browser> {
    all().iter().copied().find(|b| b.name == name)
}

pub fn page(name: &str) -> &'static str {
    get(name).map_or(DEFAULT_PAGE, |b| b.page)
}

impl Browser {
    /// Firefox or a fork of it: other add-on folder, other host file, no debugger.
    pub fn gecko(&self) -> bool {
        self.page.starts_with("about:")
    }
}

/// True for Firefox and its forks, also for the brand a Firefox extension reports.
pub fn is_gecko(name: &str) -> bool {
    name == "firefox" || get(name).is_some_and(Browser::gecko)
}

fn parts(exe: &str) -> (String, String) {
    let path = exe.trim().to_lowercase().replace('\\', "/");
    let file = path.rsplit('/').next().unwrap_or_default();
    let stem = file.strip_suffix(".exe").unwrap_or(file).to_string();
    (path, stem)
}

pub fn from_exe(exe: &str) -> Option<&'static str> {
    let (path, stem) = parts(exe);
    if stem.is_empty() {
        return None;
    }
    all().iter().find(|b| b.marks.iter().any(|(file, part)| *file == stem && path.contains(part))).map(|b| b.name)
}

pub fn brand(reported: &str, exe: &str) -> String {
    let reported = match reported.trim().to_lowercase().as_str() {
        "opera gx" => "opera-gx".to_string(),
        "yabrowser" | "yandex browser" => "yandex".to_string(),
        other => other.to_string(),
    };
    let seen = from_exe(exe);
    if !PLAIN.contains(&reported.as_str()) {
        return match seen {
            Some(name) if name.starts_with(&reported) => name.to_string(),
            _ => reported,
        };
    }
    if let Some(name) = seen {
        return name.to_string();
    }
    let stem = parts(exe).1.replace(' ', "-");
    if stem.is_empty() || WRAPPERS.contains(&stem.as_str()) {
        return if reported.is_empty() { "browser".into() } else { reported };
    }
    stem
}

#[cfg(windows)]
pub fn process_file(exe: &str) -> String {
    let (path, stem) = parts(exe);
    let file = path.rsplit('/').next().unwrap_or_default().to_string();
    if stem == "launcher" { file.replace("launcher", "opera") } else { file }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_browser_is_in_the_table_once() {
        for name in BUILTIN_ORDER {
            assert_eq!(BUILTIN.iter().filter(|b| b.name == *name).count(), 1, "{name}");
        }
        assert_eq!(BUILTIN.len(), BUILTIN_ORDER.len() + 1, "only chrome-for-testing is left out of the order");
        for b in BUILTIN {
            assert!(b.page.ends_with("://extensions/") || b.page == GECKO_PAGE, "{}", b.name);
            assert!(!b.marks.is_empty(), "{}", b.name);
        }
        assert!(is_gecko("librewolf") && is_gecko("firefox") && !is_gecko("brave") && !is_gecko("odd"));
        assert_eq!(page("opera-gx"), "opera://extensions/");
        assert_eq!(page("nothing-known"), "chrome://extensions/");
    }

    #[test]
    fn browser_add_writes_a_file_that_reads_back() {
        let dir = std::env::temp_dir().join(format!("wisply-browsers-{}", std::process::id()));
        let file = dir.join("browsers.toml");
        add_to(file.clone(), "My Browser", r"C:\Apps\My\mine.exe", Some("mine://extensions")).unwrap();
        assert!(add_to(file.clone(), "my browser", "x", None).is_err());
        add_to(file.clone(), "other", "/opt/other/other", None).unwrap();
        let list = parse_user(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].exes, &[r"C:\Apps\My\mine.exe"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn your_own_browser_is_one_toml_entry() {
        let list = parse_user(
            "[[browser]]\nname = \"My Browser\"\nexe = \"MyBrowser/app/mine.exe\"\npage = \"mine://extensions\"\n",
        )
        .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "my-browser");
        assert_eq!(list[0].page, "mine://extensions/");
        assert_eq!(list[0].exes, &["MyBrowser/app/mine.exe"]);
        let fork = parse_user(&format!(
            "[[browser]]\nname = \"mercury\"\nexe = \"Mercury/mercury.exe\"\npage = \"{GECKO_PAGE}\"\n"
        ))
        .unwrap();
        assert_eq!(fork[0].page, GECKO_PAGE);
        assert!(fork[0].gecko() && !list[0].gecko());
        assert_eq!(fork[0].hosts, os(&[r"Software\Mozilla"], &["Mozilla"], &[".mozilla"]));
        assert!(parse_user("[[browser]]\nname = \"x\"\n").is_err());
        assert!(parse_user("nonsense = [").is_err());
    }

    #[test]
    fn the_program_path_tells_the_browser() {
        let cases = [
            (r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe", "brave"),
            (r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", "edge"),
            (r"C:\Users\x\AppData\Local\Programs\Opera\122.0.5643.142\opera.exe", "opera"),
            (r"C:\Users\x\AppData\Local\Programs\Opera GX\122.0.5643.142\opera.exe", "opera-gx"),
            (r"C:\Users\x\AppData\Local\Vivaldi\Application\vivaldi.exe", "vivaldi"),
            (r"C:\Users\x\AppData\Local\Yandex\YandexBrowser\Application\browser.exe", "yandex"),
            (r"C:\Users\x\AppData\Local\Chromium\Application\chrome.exe", "chromium"),
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", "chrome"),
            (r"C:\Users\x\AppData\Local\Thorium\Application\thorium.exe", "thorium"),
            (r"C:\Users\x\AppData\Local\Perplexity\Comet\Application\comet.exe", "comet"),
            (r"C:\Users\x\AppData\Local\Supermium\Application\chrome.exe", "supermium"),
            (r"C:\Program Files\Google\Chrome Beta\Application\chrome.exe", "chrome-beta"),
            (r"C:\Program Files\BraveSoftware\Brave-Browser-Beta\Application\brave.exe", "brave-beta"),
            (r"C:\Users\x\.wisply\chrome\chrome-win64\chrome.exe", "chrome-for-testing"),
            ("/Applications/Opera GX.app/Contents/MacOS/Opera", "opera-gx"),
            ("/Applications/Arc.app/Contents/MacOS/Arc", "arc"),
            ("/opt/vivaldi/vivaldi-bin", "vivaldi"),
            ("/opt/google/chrome/chrome", "chrome"),
            ("/usr/lib/chromium/chromium", "chromium"),
            (r"C:\Program Files\Mozilla Firefox\firefox.exe", "firefox"),
            (r"C:\Program Files\Firefox Developer Edition\firefox.exe", "firefox-dev"),
            (r"C:\Program Files\Firefox Nightly\firefox.exe", "firefox-nightly"),
            (r"C:\Program Files\LibreWolf\librewolf.exe", "librewolf"),
            (r"C:\Program Files\Zen Browser\zen.exe", "zen"),
            ("/Applications/Firefox Developer Edition.app/Contents/MacOS/firefox", "firefox-dev"),
            ("/usr/lib/firefox/firefox", "firefox"),
            ("/usr/lib/firefox-developer-edition/firefox", "firefox-dev"),
        ];
        for (exe, name) in cases {
            assert_eq!(from_exe(exe), Some(name), "{exe}");
        }
        assert_eq!(from_exe(r"C:\Windows\System32\cmd.exe"), None);
        assert_eq!(from_exe(r"E:\Tools\browser.exe"), None);
        assert_eq!(from_exe(""), None);
    }

    #[test]
    fn the_brand_is_the_reported_name_unless_the_program_knows_better() {
        let vivaldi = r"C:\Users\x\AppData\Local\Vivaldi\Application\vivaldi.exe";
        let gx = r"E:\Games\Opera GX\122.0\opera.exe";
        assert_eq!(brand("brave", ""), "brave");
        assert_eq!(brand("Brave", vivaldi), "brave");
        assert_eq!(brand("chrome", vivaldi), "vivaldi");
        assert_eq!(brand("chromium", vivaldi), "vivaldi");
        assert_eq!(brand("opera", gx), "opera-gx");
        assert_eq!(brand("Opera GX", r"E:\Games\opera.exe"), "opera-gx");
        assert_eq!(brand("opera", r"E:\Games\opera.exe"), "opera");
        assert_eq!(brand("chromium", r"C:\Apps\Thorium\Application\thorium.exe"), "thorium");
        assert_eq!(brand("chromium", r"C:\Apps\Odd\Application\odd.exe"), "odd");
        assert_eq!(brand("chromium", r"C:\Windows\System32\cmd.exe"), "chromium");
        assert_eq!(brand("chrome for testing", r"C:\x\chrome-win64\chrome.exe"), "chrome for testing");
        assert_eq!(brand("chrome", ""), "chrome");
        assert_eq!(brand("", ""), "browser");
        assert_eq!(brand("YaBrowser", ""), "yandex");
        assert_eq!(brand("firefox", r"C:\Program Files\LibreWolf\librewolf.exe"), "librewolf");
        assert_eq!(brand("firefox", r"C:\Program Files\Mozilla Firefox\firefox.exe"), "firefox");
        assert_eq!(brand("firefox", ""), "firefox");
    }

    #[cfg(windows)]
    #[test]
    fn the_old_opera_starter_runs_as_opera() {
        assert_eq!(process_file(r"C:\Users\x\AppData\Local\Programs\Opera\launcher.exe"), "opera.exe");
        assert_eq!(process_file(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), "chrome.exe");
        assert_eq!(process_file("/Applications/Arc.app/Contents/MacOS/Arc"), "arc");
    }
}
