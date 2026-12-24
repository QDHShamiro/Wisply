//! The MCP tool `forge`: builds a 3D model with `wisply-forge` and returns the one result line plus the PNG path.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{delegate, reply_text};

pub fn tool() -> Value {
    json!({
        "name": "forge",
        "title": "Wisply Forge: 3D models",
        "description": "Builds a 3D model from .forge text: exports plus a 2x2 PNG, look at it once no warning is left. To change a model give its path and as code only the changed blocks (part, def, let; `drop NAME` removes). Grammar: wisply forge grammar.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "code": {"type": "string", "description": ".forge source (written to a temp file); with path: only the changed blocks"},
                "path": {"type": "string", "description": "an existing .forge file"},
                "out": {"type": "array", "items": {"type": "string"}, "description": "export files by extension: glb fbx obj stl 3mf step html"},
                "png": {"type": "boolean", "description": "2x2 preview image (default true)"}
            },
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": false, "destructiveHint": false, "openWorldHint": false}
    })
}

pub fn call(args: &Value) -> Value {
    call_with(args, crate::forge::locate().as_deref(), &std::env::temp_dir())
}

pub fn call_with(args: &Value, exe: Option<&Path>, tmp: &Path) -> Value {
    let text = |k: &str| args.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let mut change = None;
    let source = match (text("code"), text("path")) {
        (Some(code), path) => match write_code(tmp, code) {
            Ok(file) if path.is_some() => {
                change = Some(file.display().to_string());
                PathBuf::from(path.unwrap_or_default())
            }
            Ok(file) => file,
            Err(e) => return reply_text(&format!("err: cannot write the temp file ({e})"), true),
        },
        (None, Some(path)) => PathBuf::from(path),
        (None, None) => return reply_text("err: give code (.forge source) or path (a .forge file)", true),
    };
    let Some(exe) = exe else { return reply_text(crate::forge::missing(), true) };
    let outs: Vec<String> = args
        .get("out")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .filter(|o| !o.trim().is_empty())
        .collect();
    let png = args.get("png").and_then(Value::as_bool) != Some(false);
    let png_path = outs.first().map_or_else(|| source.clone(), PathBuf::from).with_extension("png");
    let word = if change.is_some() { "patch" } else { "build" };
    let mut argv = vec![word.to_string(), source.display().to_string()];
    if let Some(c) = change {
        argv.extend(["--with".to_string(), c]);
    }
    if !outs.is_empty() {
        argv.push("-o".into());
        argv.extend(outs);
    }
    if png {
        argv.extend(["--png".to_string(), png_path.display().to_string()]);
    }
    let mut done = delegate(exe, &argv, None, None);
    let failed = done["isError"].as_bool().unwrap_or(true);
    if png && !failed && png_path.is_file() {
        let line = done["content"][0]["text"].as_str().unwrap_or("");
        done["content"][0]["text"] = json!(format!("{line}\npng: {}", png_path.display()));
    }
    if text("path").is_none() {
        // the place to send the next change to
        let line = done["content"][0]["text"].as_str().unwrap_or("");
        done["content"][0]["text"] = json!(format!("{line}\npath: {}", source.display()));
    }
    done
}

/// Same code, same file, so a repeated call overwrites its own picture instead of piling up files.
fn write_code(tmp: &Path, code: &str) -> std::io::Result<PathBuf> {
    let dir = tmp.join("wisply-forge-mcp");
    fs::create_dir_all(&dir)?;
    let mut hash = DefaultHasher::new();
    code.hash(&mut hash);
    let file = dir.join(format!("forge-{:08x}.forge", hash.finish() as u32));
    fs::write(&file, code)?;
    Ok(file)
}
