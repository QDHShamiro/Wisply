use std::fmt::Write as _;

use wisply_core::local_parts;

use super::{Proof, Step, clock};

pub(super) fn step_line(s: &Step) -> String {
    let args = s.args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(" ");
    format!("{} {args}", s.cmd).trim().to_string()
}

pub(super) fn errors_md(p: &Proof) -> String {
    let mut out = format!("# Errors while proving \"{}\"\n\n", p.name);
    if p.errors.is_empty() {
        out.push_str("none\n");
    }
    for (t, kind, text) in &p.errors {
        let _ = writeln!(out, "- {} {kind}: {text}", clock(t - p.t0));
    }
    out
}

pub(super) fn steps_md(p: &Proof, took: f64, video: Option<&str>) -> String {
    let [y, mo, d, h, mi, _] = local_parts(p.t0);
    let mut out = format!(
        "# Proof: {}\n\nstarted {y}-{mo:02}-{d:02} {h:02}:{mi:02}, {} long, {} steps, {} failed, {} errors\n",
        p.name,
        clock(took),
        p.steps.len(),
        p.steps.iter().filter(|s| !s.ok).count(),
        p.errors.len()
    );
    if let Some(v) = video {
        let _ = writeln!(out, "video: {v}");
    }
    out.push_str("\n| # | at | step | result | screenshot |\n|---|---|---|---|---|\n");
    for (i, s) in p.steps.iter().enumerate() {
        let shot = s.image.as_deref().map_or(String::new(), |f| format!("![]({f})"));
        let result = if s.ok { format!("ok {}", s.note) } else { format!("FAILED {}", s.note) };
        let cell = |t: &str| t.replace('|', "\\|");
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {shot} |",
            i + 1,
            clock(s.t - p.t0),
            cell(&step_line(s)),
            cell(result.trim())
        );
    }
    out
}

pub(super) fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub(super) fn report_html(p: &Proof, took: f64, video: bool) -> String {
    let failed = p.steps.iter().filter(|s| !s.ok).count();
    let mut out = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Proof: {name}</title><style>\
body{{font:15px system-ui,sans-serif;margin:24px auto;max-width:1100px;padding:0 16px;color:#1d1d1f;background:#fafafa}}\
h1{{font-size:22px;margin:0 0 4px}}.sum{{color:#555;margin-bottom:16px}}video{{width:100%;border-radius:8px;background:#000}}\
table{{border-collapse:collapse;width:100%;margin-top:12px}}td,th{{border-bottom:1px solid #ddd;padding:8px;text-align:left;vertical-align:top}}\
.bad{{color:#b3261e;font-weight:600}}.ok{{color:#1b6e3a}}img{{width:260px;border:1px solid #ddd;border-radius:4px}}\
code{{background:#eee;padding:1px 4px;border-radius:3px}}</style></head><body>\
<h1>Proof: {name}</h1><div class=\"sum\">{took} long &middot; {n} steps &middot; {failed} failed &middot; {e} errors</div>",
        name = esc(&p.name),
        took = clock(took),
        n = p.steps.len(),
        e = p.errors.len()
    );
    if video {
        out.push_str("<video src=\"video.mp4\" controls></video>");
    }
    out.push_str("<h2>Errors</h2>");
    if p.errors.is_empty() {
        out.push_str("<p class=\"ok\">none</p>");
    } else {
        out.push_str("<table>");
        for (t, kind, text) in &p.errors {
            let _ = write!(
                out,
                "<tr><td>{}</td><td class=\"bad\">{}</td><td>{}</td></tr>",
                clock(t - p.t0),
                esc(kind),
                esc(text)
            );
        }
        out.push_str("</table>");
    }
    out.push_str("<h2>Steps</h2><table><tr><th>#</th><th>at</th><th>step</th><th>result</th><th>after</th></tr>");
    for (i, s) in p.steps.iter().enumerate() {
        let img = s.image.as_deref().map_or(String::new(), |f| format!("<a href=\"{f}\"><img src=\"{f}\"></a>"));
        let (class, word) = if s.ok { ("ok", "ok") } else { ("bad", "failed") };
        let _ = write!(
            out,
            "<tr><td>{}</td><td>{}</td><td><code>{}</code></td><td><span class=\"{class}\">{word}</span> {}</td><td>{img}</td></tr>",
            i + 1,
            clock(s.t - p.t0),
            esc(&step_line(s)),
            esc(&s.note)
        );
    }
    out.push_str("</table></body></html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_is_escaped() {
        assert!(esc("<a href=\"x\">&").starts_with("&lt;a href=&quot;x&quot;&gt;&amp;"));
    }
}
