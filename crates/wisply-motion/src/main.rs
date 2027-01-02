//! `wisply motion`: edit videos from the command line or let an AI agent do it
//! (MCP server). Projects are plain JSON files (`*.motion.json`).

use clap::{Parser, Subcommand};
use serde_json::Value;
use wisply_motion::{mcp, studio, tools};

#[derive(Parser)]
#[command(
    name = "wisply-motion",
    version,
    about = "Fast open source video editor for people and AI agents",
    long_about = "Fast open source video editor for people and AI agents.\n\n\
Projects are JSON files (*.motion.json); every command edits one and can be undone.\n\
Quick start:\n  wisply motion new edit.motion.json --media clip1.mp4 clip2.mp4\n  wisply motion info edit.motion.json\n  \
wisply motion silence edit.motion.json\n  wisply motion render edit.motion.json --out final.mp4\n\n\
AI agents: run `wisply motion mcp` as an MCP server (same commands as tools)."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)] // built once per run
enum Command {
    #[command(flatten)]
    Tool(tools::Tool),
    /// Open the Wisply Editor for a project in the browser.
    Studio(studio::StudioArgs),
    /// Run as an MCP server on stdin/stdout (for Claude, Codex and other agents).
    Mcp,
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        Command::Mcp => mcp::serve().map(|_| Value::Null),
        Command::Studio(a) => studio::studio(a),
        Command::Tool(t) => {
            let name = t.name();
            t.run().map_err(|e| e.context(format!("{name} failed")))
        }
    };
    match result {
        Ok(Value::Null) => {}
        Ok(Value::String(s)) => println!("{s}"),
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }
}
