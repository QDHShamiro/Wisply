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

pub const ORDER: &[&str] = &["brave", "chrome", "edge", "vivaldi", "opera", "opera-gx", "arc", "yandex", "chromium"];
const PLAIN: &[&str] = &["", "browser", "chrome", "chromium"];
const WRAPPERS: &[&str] = &["cmd", "conhost", "sh", "bash", "wisply", "wisply-full"];
const DEFAULT_PAGE: &str = "chrome://extensions/";

pub const ALL: &[Browser] = &[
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
];

pub fn get(name: &str) -> Option<&'static Browser> {
    ALL.iter().find(|b| b.name == name)
}

pub fn page(name: &str) -> &'static str {
    get(name).map_or(DEFAULT_PAGE, |b| b.page)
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
    ALL.iter().find(|b| b.marks.iter().any(|(file, part)| *file == stem && path.contains(part))).map(|b| b.name)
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
        for name in ORDER {
            assert_eq!(ALL.iter().filter(|b| b.name == *name).count(), 1, "{name}");
        }
        for b in ALL {
            assert!(b.page.ends_with("://extensions/"), "{}", b.name);
            assert!(!b.marks.is_empty(), "{}", b.name);
        }
        assert_eq!(page("opera-gx"), "opera://extensions/");
        assert_eq!(page("thorium"), "chrome://extensions/");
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
            (r"C:\Users\x\.wisply\chrome\chrome-win64\chrome.exe", "chrome-for-testing"),
            ("/Applications/Opera GX.app/Contents/MacOS/Opera", "opera-gx"),
            ("/Applications/Arc.app/Contents/MacOS/Arc", "arc"),
            ("/opt/vivaldi/vivaldi-bin", "vivaldi"),
            ("/opt/google/chrome/chrome", "chrome"),
            ("/usr/lib/chromium/chromium", "chromium"),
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
        assert_eq!(brand("chromium", r"C:\Windows\System32\cmd.exe"), "chromium");
        assert_eq!(brand("chrome for testing", r"C:\x\chrome-win64\chrome.exe"), "chrome for testing");
        assert_eq!(brand("chrome", ""), "chrome");
        assert_eq!(brand("", ""), "browser");
        assert_eq!(brand("YaBrowser", ""), "yandex");
    }

    #[cfg(windows)]
    #[test]
    fn the_old_opera_starter_runs_as_opera() {
        assert_eq!(process_file(r"C:\Users\x\AppData\Local\Programs\Opera\launcher.exe"), "opera.exe");
        assert_eq!(process_file(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), "chrome.exe");
        assert_eq!(process_file("/Applications/Arc.app/Contents/MacOS/Arc"), "arc");
    }
}
