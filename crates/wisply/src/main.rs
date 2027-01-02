mod aim;
mod archive;
mod brief;
mod browsers;
mod call;
mod client;
mod codemode;
mod credits;
mod daemon;
mod filelock;
mod forge;
mod goalbrake;
mod headless;
mod here;
mod hidden;
mod hook;
mod hookform;
mod host;
mod job;
mod junk;
mod kept;
mod kit;
mod launch;
mod line;
mod lint;
mod local;
mod mcp;
mod more;
mod motion;
mod peek;
mod permit;
mod pipe;
mod prewarn;
mod proctree;
mod progress;
mod pupil;
mod pyramid;
mod reads;
mod readstate;
mod readview;
mod review;
mod risk;
mod rivals;
mod scout;
mod search;
mod setup;
mod skill;
mod spawn;
mod startrules;
mod statusline;
#[cfg(windows)]
mod testapp;
mod testhint;
mod typein;
mod update;
#[cfg(windows)]
mod voice;
mod waitfor;
mod waits;
mod webmark;
mod webtest;

use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    spawn::seal_output();
    wisply_proto::pin_home();
    here::leave_path(None);
    update::path_git();
    let args: Vec<String> = env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if env::var_os(here::TYPED).is_some() {
        unsafe { env::remove_var(here::TYPED) };
        return launch::claude(&wisply_proto::home(), &args, true);
    }
    if env::current_exe().is_ok_and(|exe| setup::double_clicked(&exe, &args)) {
        return setup::from_double_click(&wisply_proto::home());
    }
    let first = args.first().map(String::as_str).unwrap_or("");
    if let Some(text) = own_help(&args) {
        println!("{text}");
        return ExitCode::SUCCESS;
    }
    match first {
        "mcp" => mcp::serve(args.iter().any(|a| a == "--plugin")),
        "host" => host::serve(args.get(1).map(String::as_str).unwrap_or("")),
        "hook" if args.get(1).is_some_and(|a| a == "post") => hook::post(),
        "hook" if args.get(1).is_some_and(|a| a == "permission") => return permit::run(&wisply_proto::home()),
        origin if origin.starts_with("chrome-extension://") => host::serve(origin),
        // Firefox starts the host with the host file and the add-on id.
        file if file.ends_with(".json") && args.get(1).is_some_and(|id| id == setup::place::GECKO_ID) => {
            host::serve(&format!("moz-extension://{}", setup::place::GECKO_ID))
        }
        "statusline" => return statusline::run(&args[1..]),
        "credits" => return credits::run(&args[1..]),
        "version" | "--version" => println!("{}", env!("CARGO_PKG_VERSION")),
        "daemon" if daemon::may_serve() => return daemon::serve(),
        #[cfg(windows)]
        "voice-session" | "voice-watch" => return voice::main(&args),
        #[cfg(windows)]
        "testapp" => testapp::main(&args),
        "claude-start" => return launch::main(&args),
        "claude" if here::claude(&args) => return launch::claude(&wisply_proto::home(), &args, false),
        _ => return client::run(&args),
    }
    ExitCode::SUCCESS
}

const RUN_HERE: &[&str] = &["update", "headless", "ui", "squeeze", "version"];

fn own_help(args: &[String]) -> Option<String> {
    let by_help = ["help", "-h", "--help"].contains(&args.first()?.as_str());
    let args = if by_help { &args[1..] } else { args };
    let first = args.first()?.as_str();
    let here = wisply_core::CLIENT.contains(&first)
        || RUN_HERE.contains(&first)
        || (first == "wait" && args.get(1).is_some_and(|a| a == "ci" || a == "until"))
        || (first == "memory" && args.get(1).is_some_and(|a| a == "bench"));
    let own = args[1..].iter().position(|a| a == "--").map_or(&args[1..], |end| &args[1..end]);
    let asks = by_help
        || wisply_core::wants_help(args).as_deref() == Some(first)
        || own.first().is_some_and(|a| a == "help")
        || own.iter().any(|a| a == "-h");
    if !here || !asks {
        return None;
    }
    Some(daemon::help_for(Some(first)).unwrap_or_else(|fail| fail.text()))
}

#[cfg(test)]
mod help_tests {
    use super::own_help;

    fn argv(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn help_flags_on_local_commands_print_help_and_never_run_them() {
        for line in [
            "uninstall --help",
            "uninstall help",
            "uninstall -h --purge",
            "setup -h",
            "doctor --fix -h",
            "wait ci --help",
            "help doctor",
            "--help setup",
        ] {
            assert!(own_help(&argv(line)).is_some_and(|text| !text.starts_with("err:")), "{line}");
        }
        assert!(own_help(&argv("uninstall --help")).is_some_and(|text| text.contains("uninstall [--purge]")));
        assert!(own_help(&argv("daemon --help")).is_some_and(|text| text.contains("nothing to run by hand")));
        for line in [
            "setup",
            "uninstall --purge",
            "kit add x y -- tool --help",
            "snap --help",
            "help snap",
            "help",
            "wait 200 --help",
        ] {
            assert_eq!(own_help(&argv(line)), None, "{line}");
        }
    }
}
