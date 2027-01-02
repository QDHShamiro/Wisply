//! Textures, models and sounds of the Minecraft that is installed here.
//! They belong to Mojang, so they are read and never shipped.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;

pub struct Jar {
    file: std::sync::Mutex<File>,
    entries: HashMap<String, (u64, u32, u32, u16)>,
    pub path: PathBuf,
}

const MOST: u32 = 64 << 20;

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

impl Jar {
    pub fn open(path: &Path) -> Result<Jar> {
        let mut file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        let size = file.metadata()?.len();
        let tail = size.min(66_000);
        file.seek(SeekFrom::Start(size - tail))?;
        let mut end = Vec::new();
        file.read_to_end(&mut end)?;
        let at = end.windows(4).rposition(|w| w == b"PK\x05\x06").context("not a jar")?;
        if at + 22 > end.len() {
            bail!("the jar is cut off");
        }
        let (count, len, start) = (u16_at(&end, at + 10), u32_at(&end, at + 12), u32_at(&end, at + 16));
        if len > MOST {
            bail!("the jar has too many files");
        }
        file.seek(SeekFrom::Start(start as u64))?;
        let mut dir = vec![0; len as usize];
        file.read_exact(&mut dir)?;
        let mut entries = HashMap::new();
        let mut i = 0;
        for _ in 0..count {
            if i + 46 > dir.len() {
                break;
            }
            let (name, extra, note) = (u16_at(&dir, i + 28), u16_at(&dir, i + 30), u16_at(&dir, i + 32));
            let to = i + 46 + name as usize;
            let Some(text) = dir.get(i + 46..to).and_then(|b| std::str::from_utf8(b).ok()) else { break };
            if let Some(short) = text.strip_prefix("assets/minecraft/") {
                let e = (u32_at(&dir, i + 42) as u64, u32_at(&dir, i + 20), u32_at(&dir, i + 24), u16_at(&dir, i + 10));
                entries.insert(short.to_string(), e);
            }
            i = to + extra as usize + note as usize;
        }
        if !entries.contains_key("models/block/stone.json") {
            bail!("{} holds no Minecraft models", path.display());
        }
        Ok(Jar { file: file.into(), entries, path: path.to_path_buf() })
    }

    /// The newest Minecraft on this PC.
    pub fn find() -> Result<Jar> {
        if let Some(p) = std::env::var_os("WISPLY_MINECRAFT_JAR") {
            return Jar::open(Path::new(&p));
        }
        let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        for (dir, depth) in places() {
            look(&dir, depth, &mut found);
        }
        found.sort();
        found.iter().rev().find_map(|(_, p)| Jar::open(p).ok()).ok_or_else(|| {
            anyhow!(
                "no Minecraft found on this PC: start the Java edition once, or set WISPLY_MINECRAFT_JAR to its jar"
            )
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    pub fn bytes(&self, name: &str) -> Result<Vec<u8>> {
        let &(at, packed, size, method) = self.entries.get(name).ok_or_else(|| anyhow!("Minecraft has no {name}"))?;
        if size > MOST || packed > MOST {
            bail!("{name} is too large");
        }
        let mut file = self.file.lock().map_err(|_| anyhow!("the jar is locked"))?;
        file.seek(SeekFrom::Start(at))?;
        let mut head = [0; 30];
        file.read_exact(&mut head)?;
        file.seek(SeekFrom::Current(u16_at(&head, 26) as i64 + u16_at(&head, 28) as i64))?;
        let mut raw = vec![0; packed as usize];
        file.read_exact(&mut raw)?;
        if method == 0 {
            return Ok(raw);
        }
        let mut out = Vec::with_capacity(size as usize);
        flate2::read::DeflateDecoder::new(&raw[..]).take(MOST as u64).read_to_end(&mut out)?;
        Ok(out)
    }

    pub fn json(&self, name: &str) -> Result<Value> {
        serde_json::from_slice(&self.bytes(name)?).with_context(|| name.to_string())
    }

    pub fn image(&self, name: &str) -> Result<Image> {
        Image::read(&self.bytes(name)?).with_context(|| name.to_string())
    }
}

fn minecraft() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(d) = std::env::var_os("APPDATA") {
        out.push(PathBuf::from(d).join(".minecraft"));
    }
    if let Some(h) = std::env::var_os("HOME") {
        out.push(PathBuf::from(&h).join(".minecraft"));
        out.push(PathBuf::from(&h).join("Library/Application Support/minecraft"));
    }
    out
}

fn places() -> Vec<(PathBuf, usize)> {
    let mut out = Vec::new();
    for home in minecraft() {
        out.push((home.join("versions"), 2));
        out.push((home.join(".fabric/remappedJars"), 2));
        let Ok(text) = std::fs::read(home.join("launcher_profiles.json")) else { continue };
        let profiles: Value = serde_json::from_slice(&text).unwrap_or_default();
        for p in profiles["profiles"].as_object().into_iter().flat_map(|o| o.values()) {
            if let Some(dir) = p["gameDir"].as_str() {
                out.push((Path::new(dir).join(".fabric/remappedJars"), 2));
            }
        }
    }
    let other = [
        ("APPDATA", "PrismLauncher/libraries/com/mojang/minecraft"),
        ("APPDATA", "ModrinthApp/meta/versions"),
        ("USERPROFILE", "curseforge/minecraft/Install/versions"),
        ("HOME", ".local/share/PrismLauncher/libraries/com/mojang/minecraft"),
    ];
    out.extend(other.iter().filter_map(|(k, p)| Some((PathBuf::from(std::env::var_os(k)?).join(p), 2))));
    out
}

fn look(dir: &Path, depth: usize, found: &mut Vec<(std::time::SystemTime, PathBuf)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(meta)) = (e.path(), e.metadata()) else { continue };
        if meta.is_dir() && depth > 0 {
            look(&path, depth - 1, found);
        } else if meta.len() > 10 << 20 && path.extension().is_some_and(|x| x == "jar") {
            found.push((meta.modified().unwrap_or(std::time::UNIX_EPOCH), path));
        }
    }
}

fn kept(url: &str, file: &Path) -> Result<Vec<u8>> {
    if !file.is_file() {
        motion_media::fetch::download(url, file, MOST as u64)?;
    }
    Ok(std::fs::read(file)?)
}

/// The list of all files of the newest game: from Mojang, like the launcher
/// loads it, and kept.
fn index(dir: &Path) -> Result<Value> {
    let file = dir.join("index.json");
    if let Ok(v) = std::fs::read(&file).map_err(anyhow::Error::from).and_then(|b| Ok(serde_json::from_slice(&b)?)) {
        return Ok(v);
    }
    let note = dir.join("version.json");
    let ask = |url: &str| -> Result<Value> {
        let _ = std::fs::remove_file(&note);
        let v = serde_json::from_slice(&kept(url, &note)?);
        let _ = std::fs::remove_file(&note);
        Ok(v?)
    };
    let all = ask("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")?;
    let newest = all["versions"].as_array().into_iter().flatten().find(|v| v["id"] == all["latest"]["release"]);
    let url = newest.and_then(|v| v["url"].as_str()).filter(|u| u.starts_with("https://piston-meta.mojang.com/"));
    let version = ask(url.context("Mojang names no version")?)?;
    let url = version["assetIndex"]["url"].as_str().filter(|u| u.starts_with("https://piston-meta.mojang.com/"));
    Ok(serde_json::from_slice(&kept(url.context("Mojang names no files")?, &file)?)?)
}

/// A sound like `entity.player.attack.crit`: a file of the game, `pick`
/// chooses between its versions. Files that are not on this PC come from
/// Mojang once and are kept. None when the game has no such sound.
pub fn sound(name: &str, pick: usize) -> Result<Option<PathBuf>> {
    let dir = motion_media::fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?.join("minecraft");
    let index = index(&dir)?;
    let get = |key: &str, to: &Path| -> Result<bool> {
        let Some(hash) = index["objects"][key]["hash"].as_str() else { return Ok(false) };
        if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("the list of the game's files is damaged");
        }
        let part = format!("{}/{hash}", &hash[..2]);
        if let Some(p) = minecraft().iter().map(|m| m.join("assets/objects").join(&part)).find(|p| p.is_file()) {
            std::fs::create_dir_all(to.parent().unwrap_or(to))?;
            std::fs::copy(p, to)?;
        } else {
            kept(&format!("https://resources.download.minecraft.net/{part}"), to)?;
        }
        Ok(true)
    };
    let list = dir.join("sounds.json");
    if !list.is_file() && !get("minecraft/sounds.json", &list)? {
        return Ok(None);
    }
    let sounds: Value = serde_json::from_slice(&std::fs::read(&list)?)?;
    let mut name = name.to_string();
    for _ in 0..4 {
        let Some(all) = sounds[&name]["sounds"].as_array().filter(|a| !a.is_empty()) else { return Ok(None) };
        let n = pick % all.len();
        let one = &all[n];
        let Some(id) = one.as_str().or(one["name"].as_str()).map(|i| i.trim_start_matches("minecraft:")) else { break };
        if one["type"] == "event" {
            name = id.to_string();
            continue;
        }
        let to = dir.join("sounds").join(format!("{name}.{n}.ogg"));
        return Ok((to.is_file() || get(&format!("minecraft/sounds/{id}.ogg"), &to)?).then_some(to));
    }
    Ok(None)
}

#[derive(Debug, Clone)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn read(bytes: &[u8]) -> Result<Image> {
        let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info()?;
        let mut buf = vec![0; r.output_buffer_size().context("the picture is too large")?];
        let info = r.next_frame(&mut buf)?;
        let rgba = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::GrayscaleAlpha => {
                buf.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect()
            }
            other => bail!("a picture with {other:?} colours"),
        };
        Ok(Image { w: info.width, h: info.height, rgba })
    }

    pub fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y.min(self.h - 1) * self.w + x.min(self.w - 1)) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    /// Nearest pixel of the part `size` high from row `y`.
    pub fn square(&self, y: u32, size: u32, to: u32) -> Vec<u8> {
        (0..to * to).flat_map(|i| self.at(i % to * self.w / to, y + i / to * size / to)).collect()
    }
}
