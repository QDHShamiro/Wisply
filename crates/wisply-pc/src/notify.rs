use std::fs::OpenOptions;
use std::io::Write;
use std::thread;
use std::time::Duration;

use crate::plat::shell;

const WAIT: Duration = Duration::from_secs(20);
/// The names `wisply setup` writes down for Windows: who a message is from, and what a click on it opens.
pub const APP: &str = "Wisply.Window";
pub const LINK: &str = "wisply-open";
/// Without them the message comes from PowerShell.
const OLD_APP: &str = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";
const MAX_CHARS: usize = 220;
const TAG_MAX: usize = 60;
/// For a check without a message on the screen: it goes into this file.
const FILE_ENV: &str = "WISPLY_NOTIFY_FILE";

fn clip(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(MAX_CHARS).collect()
}

/// Everything but plain letters as a number: PowerShell also ends a text at the curly quotes.
fn xml(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || " .,:-/()".contains(c);
    let known = |c: &char| !matches!(*c, '\u{fffe}' | '\u{ffff}');
    clip(text).chars().filter(known).map(|c| if plain(c) { c.into() } else { format!("&#{};", c as u32) }).collect()
}

/// `link` is the page of the Wisply window a click opens. Without the names `wisply setup` writes there is no click.
pub fn windows_script(title: &str, body: &str, link: Option<&str>) -> String {
    let link = link.unwrap_or("");
    let click = if link.is_empty() {
        String::new()
    } else {
        format!(" activationType=''protocol'' launch=''{LINK}:{}''", xml(link))
    };
    format!(
        "$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; \
         $null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]; \
         $app = '{OLD_APP}'; $click = ''; \
         if (Test-Path 'HKCU:\\Software\\Classes\\AppUserModelId\\{APP}') {{ $app = '{APP}'; $click = '{click}' }}; \
         $x = New-Object Windows.Data.Xml.Dom.XmlDocument; \
         $x.LoadXml('<toast' + $click + '><visual><binding template=''ToastGeneric''><text>{}</text><text>{}</text></binding></visual></toast>'); \
         $t = [Windows.UI.Notifications.ToastNotification]::new($x); $t.Tag = '{}'; \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($app).Show($t)",
        xml(title),
        xml(body),
        tag(title, link),
    )
}

/// A new message takes the place of the one before from the same session.
fn tag(title: &str, link: &str) -> String {
    let from = if link.is_empty() { title } else { link };
    from.chars().filter(char::is_ascii_alphanumeric).chain(['w']).take(TAG_MAX).collect()
}

pub fn mac_script(title: &str, body: &str) -> String {
    let quote = |t: &str| clip(t).replace('\\', "\\\\").replace('"', "\\\"");
    format!("display notification \"{}\" with title \"{}\"", quote(body), quote(title))
}

fn run(title: &str, body: &str, link: Option<&str>) {
    if let Some(file) = std::env::var_os(FILE_ENV) {
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(file) {
            let _ = writeln!(f, "{} | {} | {}", clip(title), clip(body), link.unwrap_or(""));
        }
    } else if cfg!(windows) {
        let script = windows_script(title, body, link);
        shell::run(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script],
            WAIT,
        );
    } else if cfg!(target_os = "macos") {
        shell::run("osascript", &["-e", &mac_script(title, body)], WAIT);
    } else {
        shell::run("notify-send", &["-a", "Wisply", "-u", "normal", &clip(title), &clip(body)], WAIT);
    }
}

pub fn send(title: &str, body: &str) {
    open(title, body, None);
}

/// Like `send`, and a click opens this page of the Wisply window, like `agents/1a2b3c4d`.
pub fn open(title: &str, body: &str, link: Option<&str>) {
    let (title, body, link) = (title.to_string(), body.to_string(), link.map(String::from));
    let _ = thread::Builder::new().name("pc-notify".into()).spawn(move || run(&title, &body, link.as_deref()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore]
    fn one_real_notification() {
        run("Wisply PC", "test notification from wisply pc (it never takes focus)", None);
    }

    #[test]
    fn quotes_cannot_break_out_of_the_scripts() {
        let w = windows_script("it's", "a\u{2019}; Remove-Item <x> $(y) \u{1f600}", Some("agents/a'b"));
        assert!(
            w.contains("<text>it&#39;s</text><text>a&#8217;&#59; Remove-Item &#60;x&#62; &#36;(y) &#128512;</text>"),
            "{w}"
        );
        assert!(w.contains("launch=''wisply-open:agents/a&#39;b''") && w.contains("$t.Tag = 'agentsabw'"), "{w}");
        assert!(!w.contains('"') && !windows_script("a", "b", None).contains("launch"));
        let m = mac_script("t\"x", "b\\\"; do shell script \"x");
        assert_eq!(m, "display notification \"b\\\\\\\"; do shell script \\\"x\" with title \"t\\\"x\"");
        assert!(clip(&"x".repeat(500)).len() == MAX_CHARS && clip("a\nb") == "ab");
    }
}
