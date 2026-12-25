use std::fs;
use std::path::Path;

use base64::Engine;
use serde_json::{Value, json};
use wisply_core::{Call, Fail};

use super::super::Daemon;

const TEXT_MAX: usize = 200_000;
const IMAGE_MAX: u64 = 8_000_000;
const IMAGES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
];

fn version(path: &str) -> Value {
    let p = Path::new(path);
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some((_, mime)) = IMAGES.iter().find(|(e, _)| *e == ext) {
        match fs::metadata(p).map(|m| m.len()) {
            Err(_) => return json!({"kind": "missing"}),
            Ok(n) if n > IMAGE_MAX => return json!({"kind": "big"}),
            Ok(_) => {}
        }
        return match fs::read(p) {
            Ok(raw) => json!({"kind": "image", "src": format!("data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(raw))}),
            Err(_) => json!({"kind": "missing"}),
        };
    }
    match fs::read(p) {
        Ok(raw) => {
            let text = String::from_utf8_lossy(&raw[..raw.len().min(TEXT_MAX)]).to_string();
            json!({"kind": "text", "text": text, "cut": raw.len() > TEXT_MAX})
        }
        Err(_) => json!({"kind": "missing"}),
    }
}

/// The open comparisons. The window shows them one after the other, so only the first one brings its two versions.
pub fn open(d: &Daemon) -> Value {
    shown(&wisply_think::blind_open(&d.home))
}

fn shown(list: &Value) -> Value {
    let item = |(i, e): (usize, &Value)| {
        let mut one = json!({"run": e["run"], "name": e["name"], "n": e["n"]});
        if i == 0 {
            let side = |k: &str| version(e["paths"][k].as_str().unwrap_or_default());
            (one["a"], one["b"]) = (side("1"), side("2"));
        }
        one
    };
    let items: Vec<Value> = list.as_array().into_iter().flatten().enumerate().map(item).collect();
    json!({ "open": items })
}

pub fn pick(d: &Daemon, c: &Call) -> Result<Value, Fail> {
    let (Some(run), Some(n), Some(verdict)) = (c.pos.get(1), c.pos.get(2).and_then(|n| n.parse().ok()), c.pos.get(3))
    else {
        return Err(Fail::hint("which comparison?", "wisply board blind-pick <run> <n> 1|2|same"));
    };
    let winner = wisply_think::blind_pick(&d.home, run, n, verdict).map_err(Fail::new)?;
    Ok(json!({ "winner": winner }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_comparison_brings_its_versions() {
        let one = |n: i64| json!({"run": "r", "name": "x", "n": n, "paths": {"1": "gone.txt", "2": "gone.png"}});
        let out = shown(&json!([one(1), one(2)]));
        assert_eq!(out["open"][0]["a"]["kind"], "missing");
        assert_eq!(out["open"][1], json!({"run": "r", "name": "x", "n": 2}));
        assert_eq!(shown(&Value::Null), json!({"open": []}));
    }

    #[test]
    fn big_images_say_so_instead_of_gone() {
        let dir = std::env::temp_dir().join(format!("wisply-blind-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let big = dir.join("a.png");
        fs::File::create(&big).unwrap().set_len(IMAGE_MAX + 1).unwrap();
        assert_eq!(version(&big.to_string_lossy())["kind"], "big");
        assert_eq!(version(&dir.join("gone.png").to_string_lossy())["kind"], "missing");
        let _ = fs::remove_dir_all(&dir);
    }
}
