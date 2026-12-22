use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::hookform::{self, claude_dir};

fn read(file: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(file).ok()?).ok()
}

/// The folders Claude Code installed this plugin into.
pub fn roots(claude: &Path) -> Vec<PathBuf> {
    let list = read(&claude.join("plugins").join("installed_plugins.json")).unwrap_or_default();
    let ours = list["plugins"].as_object().into_iter().flatten().filter(|(key, _)| key.starts_with("wisply@"));
    ours.flat_map(|(_, installs)| installs.as_array().into_iter().flatten())
        .filter_map(|install| install["installPath"].as_str().map(PathBuf::from))
        .collect()
}

pub fn direct(exe: &Path) -> bool {
    let claude = claude_dir();
    let able = hookform::knows_args(&env::var("AI_AGENT").unwrap_or_default());
    able && roots(&claude).iter().filter(|root| hookform::direct(&claude, root, exe)).count() > 0
}

pub fn restore() -> bool {
    roots(&claude_dir()).iter().filter(|root| hookform::restore(root)).count() > 0
}

fn exe_in(root: &Path) -> Option<PathBuf> {
    let all = read(&root.join("hooks").join("hooks.json"))?;
    let hook = &all["hooks"]["PreToolUse"][0]["hooks"][0];
    hook["args"].as_array()?;
    hook["command"].as_str().map(PathBuf::from).filter(|exe| exe.is_file())
}

/// A plugin update starts with the shipped hooks again; the new copy gets what the old one had.
pub fn carry(claude: &Path, before: &[PathBuf]) {
    if let Some(exe) = before.iter().find_map(|root| exe_in(root)) {
        roots(claude).iter().for_each(|root| {
            hookform::direct(claude, root, &exe);
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_plugin_update_keeps_the_hooks_without_a_shell() {
        let claude = env::temp_dir().join(format!("wisply-carry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&claude);
        let root = |version: &str| claude.join("plugins/cache/wisply/wisply").join(version);
        for version in ["1.0.0", "2.0.0"] {
            fs::create_dir_all(root(version).join("hooks")).unwrap();
            fs::write(root(version).join("hooks/hooks.json"), include_str!("../../../../hooks/hooks.json")).unwrap();
        }
        let exe = claude.join("wisply.exe");
        fs::write(&exe, "").unwrap();
        let install = |version: &str| {
            let list = json!({"plugins": {
                "other@wisply": [{"scope": "user", "installPath": claude}],
                "wisply@wisply": [{"scope": "user", "installPath": root(version)}]
            }});
            fs::write(claude.join("plugins/installed_plugins.json"), list.to_string()).unwrap();
        };
        install("1.0.0");
        let before = roots(&claude);
        assert_eq!(before, [root("1.0.0")]);
        install("2.0.0");
        carry(&claude, &before);
        assert_eq!(exe_in(&root("2.0.0")), None);
        assert!(hookform::direct(&claude, &before[0], &exe));
        carry(&claude, &before);
        assert_eq!(exe_in(&root("2.0.0")).map(|e| e.canonicalize().unwrap()), exe.canonicalize().ok());
        fs::remove_file(&exe).unwrap();
        assert_eq!(exe_in(&root("2.0.0")), None);
        fs::remove_dir_all(&claude).unwrap();
        assert!(roots(&claude).is_empty());
    }
}
