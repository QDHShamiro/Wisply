use std::net::TcpListener;
use std::sync::Arc;
use std::{env, fs, process};

use wisply_relay::hub::Hub;
use wisply_relay::{parse_keys, room_of, serve};

const LISTEN: &str = "127.0.0.1:47842";
const KEYS: &str = "/etc/wisply-relay/keys";
const USAGE: &str = "wisply-relay [--listen 127.0.0.1:47842] [--keys /etc/wisply-relay/keys] | wisply-relay room <key>";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "room") {
        match args.get(1) {
            Some(key) => println!("{}", room_of(key)),
            None => eprintln!("{USAGE}"),
        }
        return;
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return;
    }
    let listen = flag(&args, "--listen").unwrap_or_else(|| LISTEN.into());
    let path = flag(&args, "--keys").unwrap_or_else(|| KEYS.into());
    let keys = parse_keys(&fs::read_to_string(&path).unwrap_or_default());
    if keys.is_empty() {
        eprintln!("no PC keys in {path} (one key of 32+ characters per line)");
        process::exit(2);
    }
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| {
        eprintln!("cannot listen on {listen}: {e}");
        process::exit(1);
    });
    println!("wisply-relay on {listen}, {} PC(s)", keys.len());
    serve::run(&listener, &Arc::new(Hub::new(&keys)));
}
