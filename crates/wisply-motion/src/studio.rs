//! The Wisply Editor: a small web server on this computer that shows a
//! project in the browser or the Wisply window. Every edit runs the same
//! tools the CLI and AI agents use, so undo and checks work the same.

mod chat;
mod files;
mod frames;
mod http;
mod looks;
mod waves;

use std::hash::{BuildHasher, RandomState};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use clap::Args;
use motion_core::Project;
use motion_media::audio::Mixer;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use http::{Body, Request};

/// Open the Wisply Editor for a project: preview, timeline and chat in the
/// browser. Runs until it is stopped; edits from elsewhere show up at once.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct StudioArgs {
    /// Project file (`*.motion.json`); a missing one is created.
    pub project: PathBuf,
    /// Port (default: a free one).
    #[arg(long)]
    pub port: Option<u16>,
    /// Only print the address, do not open the browser.
    #[arg(long)]
    #[serde(default)]
    pub no_open: bool,
    /// End when the program that started it closes the input pipe.
    #[arg(long, hide = true)]
    #[serde(default)]
    pub tied: bool,
}

const PAGE: &str = include_str!("../studio/index.html");
const STYLE: &str = include_str!("../studio/studio.css");
const SCRIPT: &str = concat!(
    include_str!("../studio/core.js"),
    include_str!("../studio/stage.js"),
    include_str!("../studio/timeline.js"),
    include_str!("../studio/inspector.js"),
    include_str!("../studio/library.js"),
    include_str!("../studio/chat.js"),
    include_str!("../studio/main.js"),
);
const WAIT: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Export {
    running: bool,
    done: u64,
    total: u64,
    left: Option<f64>,
    text: String,
    failed: bool,
}

struct Studio {
    path: PathBuf,
    token: String,
    port: u16,
    frames: frames::Frames,
    looks: looks::Looks,
    waves: waves::Waves,
    chat: chat::Chat,
    edits: Mutex<()>,
    export: Mutex<Export>,
    stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn token() -> String {
    (0..2).map(|i| format!("{:016x}", RandomState::new().hash_one(i))).collect()
}

pub fn studio(a: StudioArgs) -> Result<Value> {
    let path = std::path::absolute(&a.project)?;
    if !path.to_string_lossy().ends_with(".motion.json") {
        bail!("{} must end with .motion.json", path.display());
    }
    if !path.exists() {
        std::fs::create_dir_all(crate::store::base_of(&path))?;
        Project::with_size(1920, 1080, 60.0).save(&path)?;
    }
    Project::load(&path)?;
    crate::recent::note(&path);
    let listener = TcpListener::bind(("127.0.0.1", a.port.unwrap_or(0))).context("the port is taken")?;
    let studio = Arc::new(Studio::new(path, listener.local_addr()?.port()));
    let url = format!("http://127.0.0.1:{}/{}/", studio.port, studio.token);
    println!("editor {url}");
    let _ = std::io::stdout().flush();
    if !a.no_open {
        open_browser(&url);
    }
    if a.tied {
        let me = studio.clone();
        std::thread::spawn(move || me.end_with_parent());
    }
    studio.serve(&listener);
    Ok(Value::Null)
}

fn open_browser(url: &str) {
    let (program, args): (&str, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    let mut cmd = std::process::Command::new(program);
    let _ = cmd.args(args).arg(url).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
}

fn stamp(path: &Path) -> String {
    let time = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let time = time.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
    time.map_or(0, |t| t.as_nanos()).to_string()
}

impl Studio {
    fn new(path: PathBuf, port: u16) -> Studio {
        Studio {
            frames: frames::Frames::start(path.clone()),
            looks: looks::Looks::start(crate::store::base_of(&path)),
            path,
            token: token(),
            port,
            waves: waves::Waves::default(),
            chat: chat::Chat::default(),
            edits: Mutex::default(),
            export: Mutex::default(),
            stop: AtomicBool::new(false),
        }
    }

    /// A running export is finished first.
    fn end_with_parent(&self) {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        while lock(&self.export).running {
            std::thread::sleep(Duration::from_millis(500));
        }
        self.chat.stop();
        std::process::exit(0);
    }

    fn serve(self: &Arc<Self>, listener: &TcpListener) {
        for stream in listener.incoming().flatten() {
            let me = self.clone();
            std::thread::spawn(move || me.talk(stream));
        }
    }

    fn talk(self: Arc<Self>, mut stream: TcpStream) {
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
        let Ok(mut reader) = stream.try_clone().map(std::io::BufReader::new) else { return };
        while let Ok(Some(mut req)) = http::read(&mut reader) {
            let body = if self.may(&req) {
                req.path = req.path[self.token.len() + 1..].to_string();
                self.answer(&mut req, &mut reader).unwrap_or_else(|e| Body::error(400, &format!("{e:#}")))
            } else {
                Body::error(403, "open the address that `wisply motion studio` printed")
            };
            let left = req.left;
            if let Body::Sound(from) = body {
                let _ = self.sound(&mut stream, from);
                let _ = stream.shutdown(std::net::Shutdown::Both);
                return;
            }
            if http::write(&mut stream, body).is_err() || left > 0 {
                return;
            }
        }
    }

    /// Only pages that know the token, asked for under this computer's own
    /// name: another site can neither guess it nor rebind to it.
    fn may(&self, req: &Request) -> bool {
        let hosts = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)];
        let ours = req.origin.as_deref().is_none_or(|o| hosts.iter().any(|h| o == format!("http://{h}")));
        let path = req.path.strip_prefix('/').and_then(|p| p.strip_prefix(self.token.as_str()));
        hosts.contains(&req.host) && ours && path.is_some_and(|p| p.starts_with('/'))
    }

    fn base(&self) -> PathBuf {
        crate::store::base_of(&self.path)
    }

    fn answer(self: &Arc<Self>, req: &mut Request, reader: &mut impl std::io::Read) -> Result<Body> {
        let post = req.method == "POST";
        match (post, req.path.as_str()) {
            (false, "/") => Ok(Body::text("text/html; charset=utf-8", PAGE)),
            (false, "/studio.css") => Ok(Body::text("text/css; charset=utf-8", STYLE)),
            (false, "/studio.js") => Ok(Body::text("text/javascript; charset=utf-8", SCRIPT)),
            (false, "/project") => self.project(),
            (false, "/catalog") => self.catalog(),
            (false, "/changed") => Ok(self.changed(&req.query("since"))),
            (false, "/frame") => {
                let tries = Some(req.query("try")).filter(|t| !t.is_empty());
                let tries = tries.map(|t| serde_json::from_str(&t)).transpose()?.unwrap_or_default();
                let want = frames::Want {
                    t: req.num("t"),
                    size: req.num("size"),
                    hits: req.query("hits") == "1",
                    keep: req.query("play") == "1",
                    tries,
                };
                self.frames.get(want)
            }
            (false, "/look") => self.looks.get(req.query("id")),
            (false, "/font") => {
                let font = motion_render::text::bundled_font(&req.query("name")).context("no such font")?;
                Ok(Body::data("font/ttf", font.to_vec(), "Cache-Control: max-age=86400\r\n".into()))
            }
            (false, "/sound") => Ok(Body::Sound(req.num("from"))),
            (false, "/wave") => self.waves.get(&motion_media::resolve(&self.base(), &req.query("src"))),
            (false, "/thumb") => files::thumb(&motion_media::resolve(&self.base(), &req.query("src")), req.num("t")),
            (false, "/find-sound") => Ok(Body::json(&crate::library::list(&req.query("q")))),
            (false, "/listen") => {
                let file = crate::library::sample(&req.query("name"))?;
                Ok(Body::data("audio/wav", std::fs::read(file)?, "Cache-Control: max-age=3600\r\n".into()))
            }
            (false, "/files") => files::list(&self.base(), &req.query("dir")),
            (false, "/export") => Ok(self.exporting()),
            (false, "/chat") => Ok(Body::json(&self.chat.state(&self.path))),
            (true, "/upload") => {
                let file = files::keep(&self.base(), &req.query("name"), req.left, reader)?;
                req.left = 0;
                Ok(Body::json(&json!({ "path": file })))
            }
            (true, "/tool") => self.tool(&req.json(reader)?),
            (true, "/export") => self.start_export(&req.json(reader)?),
            (true, "/stop") => {
                self.stop.store(true, Ordering::Relaxed);
                Ok(Body::json(&json!({})))
            }
            (true, "/chat") => {
                let v = req.json(reader)?;
                let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
                self.chat.ask(&self.path, &text("ai"), &text("text"), &text("about"))?;
                Ok(Body::json(&json!({})))
            }
            (true, "/chat-undo") => {
                let _one = lock(&self.edits);
                self.chat.undo(&self.path)?;
                Ok(Body::json(&json!({})))
            }
            (true, "/chat-stop") => {
                self.chat.stop();
                Ok(Body::json(&json!({})))
            }
            _ => Ok(Body::error(404, "nothing here")),
        }
    }

    fn project(&self) -> Result<Body> {
        let stamp = stamp(&self.path);
        let p = Project::load(&self.path)?;
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        Ok(Body::json(&json!({
            "stamp": stamp,
            "name": name.trim_end_matches(".motion.json"),
            "duration": p.duration(),
            "issues": motion_core::validate(&p),
            "project": p,
        })))
    }

    fn catalog(&self) -> Result<Body> {
        let plugins = crate::meta::plugin_list(&self.path);
        Ok(Body::json(&json!({
            "plugins": plugins["plugins"],
            "motions": motion_core::motion::Motion::ALL,
            "loops": motion_core::motion::Loop::ALL,
            "blends": motion_core::Blend::ALL,
            "sounds": crate::sound::names(),
            "ais": chat::installed(),
        })))
    }

    fn changed(&self, since: &str) -> Body {
        let end = Instant::now() + WAIT;
        loop {
            let now = stamp(&self.path);
            if now != since || Instant::now() > end {
                return Body::json(&json!({ "stamp": now }));
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }

    fn tool(&self, v: &Value) -> Result<Body> {
        let name = v["name"].as_str().context("name missing")?;
        if matches!(name, "studio" | "render") {
            bail!("the editor does not run {name} this way");
        }
        let mut args = v["args"].clone();
        if !args.is_object() {
            args = json!({});
        }
        if matches!(name, "setup" | "probe") {
            return Ok(Body::json(&crate::tools::call(name, args)?));
        }
        args[if name == "sfx" { "target" } else { "project" }] = json!(self.path);
        if name == "cutout" {
            crate::cutout::prepare(&crate::tools::arguments(name, args.clone())?)?;
        }
        if name == "sfx"
            && let Some(kind) = args["kind"].as_str().filter(|k| *k != "auto")
        {
            crate::library::sample(kind)?;
        }
        if name == "say" {
            crate::voice::prepare(&self.base(), &crate::tools::arguments(name, args.clone())?)?;
        }
        if name == "imagine" {
            let doc = crate::store::Doc::open(&self.path)?;
            let size = (doc.project.settings.width, doc.project.settings.height);
            crate::imagine::prepare(&doc.base, size, &crate::tools::arguments(name, args.clone())?)?;
        }
        if name == "grab" && args["at"].is_null() {
            return Ok(Body::json(&crate::tools::call(name, args)?));
        }
        // One edit at a time: two quick clicks must not both load the old
        // file and let the second save drop the first change.
        let _one = lock(&self.edits);
        Ok(Body::json(&crate::tools::call(name, args)?))
    }

    fn start_export(self: &Arc<Self>, v: &Value) -> Result<Body> {
        let mut args: crate::render::RenderArgs = serde_json::from_value(json!({
            "project": self.path, "out": v["out"], "scale": v["scale"], "quality": v["quality"],
        }))?;
        args.out = args.out.map(|o| self.base().join(o));
        let mut state = lock(&self.export);
        if state.running {
            bail!("a video is being made already");
        }
        *state = Export { running: true, ..Export::default() };
        drop(state);
        self.stop.store(false, Ordering::Relaxed);
        let me = self.clone();
        std::thread::spawn(move || {
            let made = crate::render::run(&args, &mut |s| {
                let mut e = lock(&me.export);
                (e.done, e.total, e.left) = (s.progress.done, s.progress.total, s.progress.left);
                !me.stop.load(Ordering::Relaxed)
            });
            let mut e = lock(&me.export);
            e.running = false;
            (e.text, e.failed) = match made {
                Ok(v) => (crate::render::short(&v), false),
                Err(err) => (format!("{err:#}"), true),
            };
        });
        Ok(Body::json(&json!({})))
    }

    fn exporting(&self) -> Body {
        let e = lock(&self.export);
        Body::json(&json!({
            "running": e.running, "done": e.done, "total": e.total,
            "left": e.left, "text": e.text, "failed": e.failed,
        }))
    }

    /// The mixed sound from second `from` to the end as one WAV stream. It
    /// is mixed while it plays, so it starts at once and needs no file.
    fn sound(&self, out: &mut TcpStream, from: f64) -> Result<()> {
        let p = Project::load(&self.path)?;
        let rate = p.settings.sample_rate;
        let mut mixer = Mixer::new(&p, &self.base())?;
        let from = from.clamp(0.0, p.duration());
        mixer.seek(from);
        let mut left = ((p.duration() - from) * f64::from(rate)).ceil() as usize;
        out.set_write_timeout(None)?;
        http::head(out, "audio/wav", 44 + left * 4)?;
        out.write_all(&wav_head(rate, left))?;
        let mut block = vec![0.0f32; 4096 * 2];
        let mut bytes = Vec::with_capacity(block.len() * 2);
        while left > 0 {
            let n = left.min(4096);
            block.fill(0.0);
            mixer.render(&mut block)?;
            bytes.clear();
            for s in &block[..n * 2] {
                bytes.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
            }
            out.write_all(&bytes)?;
            left -= n;
        }
        Ok(())
    }
}

/// Header of a 16 bit stereo WAV with `frames` frames.
fn wav_head(rate: u32, frames: usize) -> Vec<u8> {
    let data = u32::try_from(frames * 4).unwrap_or(u32::MAX - 36);
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(data.saturating_add(36)).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&rate.to_le_bytes());
    h.extend_from_slice(&(rate * 4).to_le_bytes());
    h.extend_from_slice(&4u16.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&data.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn start() -> (tempfile::TempDir, Arc<Studio>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.motion.json");
        Project::with_size(320, 180, 30.0).save(&path).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let s = Arc::new(Studio::new(path, listener.local_addr().unwrap().port()));
        let me = s.clone();
        std::thread::spawn(move || me.serve(&listener));
        (dir, s)
    }

    fn ask(s: &Studio, what: &str, head: &str, body: &str) -> String {
        let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
        let n = body.len();
        write!(c, "{what} HTTP/1.1\r\n{head}Connection: close\r\nContent-Length: {n}\r\n\r\n{body}").unwrap();
        c.shutdown(std::net::Shutdown::Write).unwrap();
        let mut out = Vec::new();
        c.read_to_end(&mut out).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn no_name_in_the_page_is_given_twice() {
        let mut seen = std::collections::HashSet::new();
        for line in SCRIPT.lines() {
            let Some(rest) =
                ["const ", "let ", "function ", "async function "].iter().find_map(|w| line.strip_prefix(w))
            else {
                continue;
            };
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
            assert!(name.is_empty() || seen.insert(name.clone()), "{name} is there twice");
        }
    }

    #[test]
    fn only_its_own_page_gets_in() {
        let (_dir, s) = start();
        let host = format!("Host: 127.0.0.1:{}\r\n", s.port);
        let url = format!("GET /{}/project", s.token);
        assert!(ask(&s, &url, &host, "").starts_with("HTTP/1.1 200"));
        for (what, head) in [
            ("GET /project", host.clone()),
            ("GET /0000/project", host.clone()),
            (url.as_str(), "Host: evil.example\r\n".into()),
            (url.as_str(), format!("{host}Origin: http://evil.example\r\n")),
        ] {
            assert!(ask(&s, what, &head, "").starts_with("HTTP/1.1 403"), "{what} {head}");
        }
    }

    #[test]
    fn edits_go_through_the_tools_and_can_be_undone() {
        let (_dir, s) = start();
        let host = format!("Host: 127.0.0.1:{}\r\n", s.port);
        let tool = format!("POST /{}/tool", s.token);
        let add = r#"{"name":"text","args":{"content":"Hi","duration":2}}"#;
        let r = ask(&s, &tool, &host, add);
        assert!(r.starts_with("HTTP/1.1 200"), "{r}");
        assert_eq!(Project::load(&s.path).unwrap().duration(), 2.0);
        ask(&s, &tool, &host, r#"{"name":"undo"}"#);
        assert_eq!(Project::load(&s.path).unwrap().duration(), 0.0);
        let r = ask(&s, &tool, &host, r#"{"name":"nope"}"#);
        assert!(r.starts_with("HTTP/1.1 400") && r.contains("unknown tool"), "{r}");
    }

    #[test]
    fn the_sound_is_as_long_as_the_rest_of_the_video() {
        let (_dir, s) = start();
        let host = format!("Host: 127.0.0.1:{}\r\n", s.port);
        let add = r#"{"name":"text","args":{"content":"Hi","duration":2}}"#;
        ask(&s, &format!("POST /{}/tool", s.token), &host, add);
        let mut c = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
        write!(c, "GET /{}/sound?from=1.5 HTTP/1.1\r\n{host}\r\n", s.token).unwrap();
        let mut out = Vec::new();
        c.read_to_end(&mut out).unwrap();
        let at = out.windows(4).position(|w| w == b"RIFF").unwrap();
        assert_eq!(out.len() - at, 44 + 24_000 * 4);
    }
}
