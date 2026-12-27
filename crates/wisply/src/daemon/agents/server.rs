use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::api::{Api, Backend};
use super::auth::Auth;
use super::board;
use super::files;
use super::jobs;
use super::limit::Guard;
use super::live;
use super::model::Row;
use super::net::{Server, parse_binds, serve, tailscale_ips};
use super::permit;
use super::relay;
use super::remote;
use super::tasks::{self, Answer, Start};
use crate::daemon::config;
use crate::daemon::pc;

const PORT: i64 = 47841;
const LOOPBACK: &str = "127.0.0.1";

static API: OnceLock<Arc<Api>> = OnceLock::new();
static RUNNING: Mutex<Option<Server>> = Mutex::new(None);

struct Live {
    home: PathBuf,
}

impl Backend for Live {
    fn rows(&self) -> Result<Vec<Row>, Fail> {
        let jobs = jobs::rows(&self.home);
        match board::sure_rows(false) {
            Ok(mut rows) => {
                rows.extend(jobs);
                Ok(rows)
            }
            Err(_) if !jobs.is_empty() => Ok(jobs),
            Err(e) => Err(e),
        }
    }

    fn tail(&self, row: &Row) -> Vec<String> {
        if jobs::is_job(row) { jobs::tail(&self.home, &row.id) } else { board::tail(row) }
    }

    fn reply(&self, row: &Row, text: &str) -> Result<(), Fail> {
        if jobs::is_job(row) {
            return Err(Fail::new("a job takes no replies"));
        }
        live::reply(&self.home, row, text)
    }

    fn stop(&self, row: &Row) -> Result<(), Fail> {
        if jobs::is_job(row) { jobs::stop(&self.home, &row.id) } else { live::end(&row.id) }
    }

    fn projects(&self) -> Vec<Value> {
        let rows = board::known();
        let cfg = config::load(&self.home);
        let mut roots: Vec<String> = config::text(&cfg, "phone_roots").split(',').map(str::to_string).collect();
        if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
            roots.push(home.to_string_lossy().to_string());
        }
        tasks::projects(&rows, &roots)
    }

    fn start(&self, s: &Start) -> Result<(), Fail> {
        board::start_fresh(&s.name, &s.dir, &s.text, &s.model, &s.effort)
    }

    fn asks(&self) -> Vec<Value> {
        let mut all = permit::list();
        for mut ask in crate::call::open_asks(&self.home) {
            ask["kind"] = json!("call");
            all.push(ask);
        }
        all
    }

    fn answer(&self, id: &str, a: &Answer) -> Result<Value, u16> {
        match permit::answer(id, a) {
            Err(404) => {
                let text = if a.note.is_empty() { a.text.clone() } else { format!("{} {}", a.text, a.note) };
                crate::call::answer_ask(&self.home, id, &text).map_err(|_| 404)
            }
            done => done,
        }
    }

    #[cfg(windows)]
    fn screen(&self, width: u32) -> Option<remote::Shot> {
        crate::daemon::desk::remote::screen(width)
    }

    #[cfg(windows)]
    fn cursor(&self) -> Option<(f64, f64)> {
        crate::daemon::desk::remote::cursor()
    }

    #[cfg(windows)]
    fn input(&self, i: &remote::Input) -> Result<(), Fail> {
        crate::daemon::desk::remote::input(i)
    }

    #[cfg(windows)]
    fn action(&self, name: &str) -> Result<(), Fail> {
        crate::daemon::desk::remote::action(name, &self.apps())
    }

    fn apps(&self) -> Vec<(String, String)> {
        remote::parse_apps(&config::text(&config::load(&self.home), "phone_apps"))
    }

    fn pc(&self) -> Value {
        let sample = pc::sample(&self.home);
        let cpu = remote::cpu_pct(sample.as_ref().and_then(|s| s.cpu));
        remote::values(sample.as_ref(), cpu, remote::gpu())
    }

    fn todos(&self) -> Vec<Value> {
        let Ok(store) = wisply_memory::Store::open(&self.home) else { return Vec::new() };
        let open = store.todos(None, true).unwrap_or_default();
        open.iter()
            .map(|t| json!({"id": t.id, "project": t.project, "task": t.task, "priority": t.priority, "status": t.status}))
            .collect()
    }

    fn folders(&self) -> Vec<(String, PathBuf)> {
        files::user_folders()
    }

    fn received(&self, path: &Path) {
        if config::on(&config::load(&self.home), "agents_notify") && crate::daemon::game::running().is_empty() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
            wisply_pc::notify::send(&format!("{name} came from the phone"), &dir);
        }
    }

    fn speech(&self, file: &Path, lang: Option<&str>) -> Result<String, Fail> {
        crate::daemon::media::said(&self.home, file, lang)
    }

    fn live(&self, argv: &[String], body: Option<&str>) -> (i32, String) {
        live::run(&live::Ask { home: &self.home, argv, cwd: "", sid: wisply_proto::WINDOW_SID, body })
    }

    fn status(&self) -> Value {
        let facts = pc::facts(&self.home);
        let guard = Guard::load(&self.home);
        let reset = guard.waiting.iter().filter(|w| !w.resumed).map(|_| guard.reset_at).max().filter(|a| *a > 0);
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "pc": {"free_gb_c": facts.free_gb, "free_ram_gb": facts.free_ram_gb, "game_mode": facts.playing},
            "build": super::extra::build_owner(&self.home),
            "limit": {"hit": guard.hit(), "reset_at": reset},
        })
    }
}

fn api(home: &Path) -> Arc<Api> {
    Arc::clone(API.get_or_init(|| {
        Arc::new(Api {
            home: home.to_path_buf(),
            auth: Auth::new(home),
            backend: Box::new(Live { home: home.to_path_buf() }),
        })
    }))
}

pub fn shared(home: &Path) -> Arc<Api> {
    api(home)
}

fn port(home: &Path) -> u16 {
    let cfg = config::load(home);
    cfg.get("phone_port").and_then(Value::as_i64).filter(|p| (1..=65535).contains(p)).unwrap_or(PORT) as u16
}

fn addresses(home: &Path) -> (Vec<IpAddr>, Vec<String>) {
    let cfg = config::load(home);
    let (mut ips, refused) = parse_binds(&config::text(&cfg, "phone_bind"));
    if config::on(&cfg, "phone_tailscale") {
        for ip in tailscale_ips() {
            if !ips.contains(&ip) {
                ips.push(ip);
            }
        }
    }
    (ips, refused)
}

pub fn ensure(home: &Path) -> Result<Vec<String>, String> {
    let mut slot = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(s) = slot.as_ref() {
        return Ok(s.addrs.iter().map(ToString::to_string).collect());
    }
    let (ips, _) = addresses(home);
    let server = serve(api(home), &ips, port(home)).map_err(|e| format!("phone API could not listen ({e})"))?;
    let list = server.addrs.iter().map(ToString::to_string).collect();
    *slot = Some(server);
    relay::start(home, port(home));
    // So the folders of the sessions are there when the phone asks for its first list.
    let _ = board::known();
    Ok(list)
}

pub fn stop() {
    if let Some(s) = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).take() {
        s.stop();
    }
    relay::stop();
}

pub fn start(home: &Path) {
    if config::on(&config::load(home), "phone_api") {
        let _ = ensure(home);
    }
}

pub fn phone_url(home: &Path, addrs: &[String]) -> String {
    relay::phone_url(home).unwrap_or_else(|| pair_url(addrs))
}

/// The address a phone can open, none if this PC only answers to itself.
pub fn far_url(home: &Path, addrs: &[String]) -> Option<String> {
    let far = addrs.iter().filter_map(|a| a.parse::<SocketAddr>().ok()).any(|a| !a.ip().is_loopback());
    relay::phone_url(home).or_else(|| far.then(|| pair_url(addrs)))
}

pub fn pair_url(addrs: &[String]) -> String {
    let parsed: Vec<SocketAddr> = addrs.iter().filter_map(|a| a.parse().ok()).collect();
    let pick = parsed.iter().find(|a| !a.ip().is_loopback()).or_else(|| parsed.first());
    pick.map_or_else(
        || format!("http://{LOOPBACK}:{PORT}"),
        |a| match a.ip() {
            IpAddr::V6(ip) => format!("http://[{ip}]:{}", a.port()),
            IpAddr::V4(ip) => format!("http://{ip}:{}", a.port()),
        },
    )
}

/// `paired <names>`, `refused` (switched off by hand), `ready on|off` or `none` (no address a phone could open).
pub fn reach(home: &Path) -> String {
    let names: Vec<String> = api(home).auth.list().into_iter().map(|d| d.name).collect();
    let on = config::on(&config::load(home), "phone_api");
    let route = relay::phone_url(home).is_some() || addresses(home).0.iter().any(|ip| !ip.is_loopback());
    match (names.is_empty(), on || !config::is_set(home, "phone_api"), route) {
        (false, true, _) => format!("paired {}", names.join(", ")),
        (_, false, _) => "refused".to_string(),
        (true, true, true) => format!("ready {}", if on { "on" } else { "off" }),
        (true, true, false) => "none".to_string(),
    }
}

pub fn describe(home: &Path) -> String {
    let cfg = config::load(home);
    let on = config::on(&cfg, "phone_api");
    let (_, refused) = addresses(home);
    let live = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut out = vec![match (on, live.as_ref()) {
        (_, Some(s)) => format!(
            "phone API on, listening on {}",
            s.addrs.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
        ),
        (true, None) => "phone API on in config but not listening (see the daemon log)".to_string(),
        (false, None) => "phone API off: wisply mobile pair".to_string(),
    }];
    if let Some(url) = relay::phone_url(home) {
        let state = relay::state();
        out.push(format!("relay: {url} ({})", if state.is_empty() { "not started" } else { state.as_str() }));
    }
    let paired = api(home).auth.list();
    out.push(format!("{} phone(s) paired", paired.len()));
    if !refused.is_empty() {
        out.push(format!("refused phone_bind: {} (only localhost and Tailscale are allowed)", refused.join(", ")));
    }
    out.join("\n")
}
