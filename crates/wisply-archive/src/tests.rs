use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::store::Sizes;
use crate::{Archive, Mode, Run, Source, discover, drop_stored, note};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisply-archive-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn chat(path: &Path) -> Source {
    Source { path: path.to_path_buf(), kind: "chat", mode: Mode::Append }
}

fn file(path: &Path) -> Source {
    Source { path: path.to_path_buf(), kind: "result", mode: Mode::Snapshot }
}

fn add(path: &Path, text: &str) {
    OpenOptions::new().create(true).append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
}

fn never() -> bool {
    false
}

fn noise(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as u8
        })
        .collect()
}

fn lines(from: usize, to: usize) -> String {
    (from..to).map(|i| format!("{{\"n\":{i},\"text\":\"line about the parser number {i}\"}}\n")).collect()
}

#[test]
fn a_growing_chat_comes_back_byte_for_byte() {
    let dir = temp("grow");
    let log = dir.join("s.jsonl");
    add(&log, &lines(0, 2000));
    let a = Archive::open(&dir.join("kept")).unwrap();
    assert_eq!(a.sync(&[chat(&log)], &never).unwrap().files, 1);
    assert_eq!(a.sync(&[chat(&log)], &never).unwrap().files, 0);
    add(&log, &lines(2000, 2100));
    a.sync(&[chat(&log)], &never).unwrap();
    let (_, back) = a.get(1).unwrap().unwrap();
    assert_eq!(back, fs::read(&log).unwrap());
    let info = a.info().unwrap();
    assert_eq!((info.docs, info.chats, info.bytes), (1, 1, back.len() as u64));
}

#[test]
fn a_slow_round_saves_as_it_goes() {
    let dir = temp("slow");
    let logs: Vec<PathBuf> = (0..3).map(|i| dir.join(format!("{i}.jsonl"))).collect();
    for (i, log) in logs.iter().enumerate() {
        add(log, &lines(i * 100, i * 100 + 100));
    }
    let sources: Vec<Source> = logs.iter().map(|log| chat(log)).collect();
    let kept = dir.join("kept");
    let seen = |hold: Duration| {
        let _ = fs::remove_dir_all(&kept);
        let mut a = Archive::open(&kept).unwrap();
        a.hold = hold;
        let reader = Archive::read(&kept).unwrap().unwrap();
        let most = Cell::new(0);
        a.sync(&sources, &|| {
            most.set(reader.info().unwrap().docs.max(most.get()));
            false
        })
        .unwrap();
        for (i, log) in logs.iter().enumerate() {
            assert_eq!(a.get(i as i64 + 1).unwrap().unwrap().1, fs::read(log).unwrap());
        }
        most.get()
    };
    assert_eq!(seen(Duration::from_secs(600)), 0);
    assert_eq!(seen(Duration::ZERO), 3);
}

#[test]
fn pictures_are_kept_in_full_and_only_once() {
    let dir = temp("pictures");
    let picture = STANDARD.encode(noise(300_000, 7));
    let log = dir.join("a.jsonl");
    add(&log, &format!("{{\"data\":\"{picture}\"}}\n{{\"again\":\"{picture}\"}}\n"));
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[chat(&log)], &never).unwrap();
    assert_eq!(a.get(1).unwrap().unwrap().1, fs::read(&log).unwrap());
    let stored: i64 = a.db.query_row("SELECT sum(length(data)) FROM block", [], |r| r.get(0)).unwrap();
    assert!(stored < 310_000, "{stored}");
}

#[test]
fn a_rewritten_file_keeps_the_old_version() {
    let dir = temp("versions");
    let out = dir.join("result.txt");
    fs::write(&out, "the first answer\n").unwrap();
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[file(&out)], &never).unwrap();
    fs::write(&out, "a second, longer answer\n").unwrap();
    a.sync(&[file(&out)], &never).unwrap();
    assert_eq!(a.get(1).unwrap().unwrap().1, b"the first answer\n");
    assert_eq!(a.get(2).unwrap().unwrap().1, b"a second, longer answer\n");
}

#[test]
fn binary_files_come_back() {
    let dir = temp("binary");
    let shot = dir.join("shot.jpg");
    let bytes = noise(50_000, 3);
    fs::write(&shot, &bytes).unwrap();
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[file(&shot)], &never).unwrap();
    assert_eq!(a.get(1).unwrap().unwrap().1, bytes);
}

#[test]
fn words_find_the_line_and_not_more() {
    let dir = temp("find");
    let log = dir.join("s.jsonl");
    add(&log, &lines(0, 500));
    add(&log, "{\"code\":\"fn send_whatsapp() {\\n    open(chat)\\n}\"}\n");
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[chat(&log)], &never).unwrap();
    let hits = a.find("WhatsApp send", 5, &never).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].line.contains("fn send_whatsapp() { open(chat) }"), "{}", hits[0].line);
    assert_eq!(a.find("whats", 5, &never).unwrap().len(), 1);
    assert!(a.find("telegram", 5, &never).unwrap().is_empty());
}

#[test]
fn later_rounds_stay_searchable() {
    let dir = temp("refill");
    let log = dir.join("s.jsonl");
    let a = Archive::open(&dir.join("kept")).unwrap();
    for word in ["apple", "banana", "cherry"] {
        add(&log, &format!("{{\"t\":\"{word}\"}}\n"));
        a.sync(&[chat(&log)], &never).unwrap();
    }
    for word in ["apple", "banana", "cherry"] {
        assert_eq!(a.find(word, 5, &never).unwrap().len(), 1, "{word}");
    }
    let blocks: i64 = a.db.query_row("SELECT count(*) FROM block", [], |r| r.get(0)).unwrap();
    assert_eq!(blocks, 1);
    assert_eq!(a.get(1).unwrap().unwrap().1, fs::read(&log).unwrap());
}

#[test]
fn secrets_are_masked_and_code_stays() {
    let dir = temp("secrets");
    let log = dir.join("s.jsonl");
    add(&log, "{\"c\":\"let token = read_token(home);\\nAPI_KEY=abc123def456ghi\"}\n");
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[chat(&log)], &never).unwrap();
    let back = String::from_utf8(a.get(1).unwrap().unwrap().1).unwrap();
    assert!(back.contains("let token = read_token(home);"), "{back}");
    assert!(back.contains("API_KEY=[secret]") && !back.contains("abc123def456"), "{back}");
}

#[test]
fn a_half_written_line_waits() {
    let dir = temp("half");
    let log = dir.join("s.jsonl");
    add(&log, "{\"a\":1}\n{\"b\":");
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[chat(&log)], &never).unwrap();
    assert_eq!(a.get(1).unwrap().unwrap().1, b"{\"a\":1}\n");
    add(&log, "2}\n");
    a.sync(&[chat(&log)], &never).unwrap();
    assert_eq!(a.get(1).unwrap().unwrap().1, fs::read(&log).unwrap());
}

#[test]
fn code_runs_are_stored_and_their_spool_goes_after_the_check() {
    let home = temp("runs");
    let run = Run { sid: "s1", cwd: "C:/x", routine: "", ok: true, args: "{}", code: "1 + 41", out: "42" };
    note(&home, &run).unwrap();
    let spool = fs::read_dir(home.join("runs")).unwrap().next().unwrap().unwrap().path();
    fs::rename(&spool, home.join("runs").join("2026-01-01.jsonl")).unwrap();
    let a = Archive::open(&home.join("kept")).unwrap();
    assert_eq!(drop_stored(&home, &a), 0);
    a.sync(&discover(None, &home), &never).unwrap();
    assert_eq!(a.info().unwrap().docs, 1);
    assert_eq!(drop_stored(&home, &a), 1);
    assert_eq!(a.find("41", 3, &never).unwrap().len(), 1);
}

fn picture(seed: usize) -> String {
    let pixels: Vec<u8> = (0..240 * 160 * 3)
        .map(|i| {
            let (x, y, grain) = (i / 3 % 240 + seed, i / 720, (i as u32 / 3).wrapping_mul(2_654_435_761) >> 29);
            (x / 2 + y / 3 + grain as usize + i % 3 * 40) as u8
        })
        .collect();
    let mut raw = Vec::new();
    let color = image::ExtendedColorType::Rgb8;
    if seed.is_multiple_of(2) {
        let to = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut raw, 80);
        image::ImageEncoder::write_image(to, &pixels, 240, 160, color).unwrap();
    } else {
        let (level, filter) = (image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive);
        let to = image::codecs::png::PngEncoder::new_with_quality(&mut raw, level, filter);
        image::ImageEncoder::write_image(to, &pixels, 240, 160, color).unwrap();
    }
    STANDARD.encode(raw)
}

fn disk(a: &Archive) -> i64 {
    a.db.query_row(
        "SELECT (SELECT sum(length(data)) FROM block) + (SELECT coalesce(sum(length(data)), 0) FROM pack)",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn pressed_chats_are_smaller_and_come_back_the_same() {
    let dir = temp("press");
    let mut a = Archive::open(&dir.join("kept")).unwrap();
    a.sizes = Sizes { block: 64 << 10, pack: 200 << 10 };
    let logs: Vec<PathBuf> = (0..6).map(|n| dir.join(format!("{n}.jsonl"))).collect();
    for (n, log) in logs.iter().enumerate() {
        add(log, &lines(n * 5000, n * 5000 + 3000));
        add(log, &format!("{{\"shot\":\"{}\",\"word\":\"pelican{n}\"}}\n", picture(n)));
        add(log, &lines(n * 5000 + 2000, n * 5000 + 4000));
        a.sync(&[chat(log)], &never).unwrap();
    }
    let before = disk(&a);
    assert!(a.press(&|| true).unwrap() == 0 && disk(&a) == before);
    let asked = Cell::new(0);
    let while_packing = || asked.replace(asked.get() + 1) >= 1;
    assert_eq!(a.press(&while_packing).unwrap(), 0);
    assert!(asked.get() > 1 && disk(&a) == before);
    assert!(a.press(&never).unwrap() > 7);
    assert!(disk(&a) < before, "{} is not under {before}", disk(&a));
    let packs: i64 = a.db.query_row("SELECT count(*) FROM pack", [], |r| r.get(0)).unwrap();
    let shots: i64 = a.db.query_row("SELECT count(*) FROM seg WHERE how>0", [], |r| r.get(0)).unwrap();
    assert!(packs > 1, "{packs}");
    let fit = (0..6).filter(|n| crate::pictures::pack(&STANDARD.decode(picture(*n)).unwrap()).is_some()).count();
    assert!(fit > 3, "{fit}");
    assert_eq!(shots, fit as i64);
    let free: i64 = a.db.query_row("PRAGMA freelist_count", [], |r| r.get(0)).unwrap();
    assert_eq!(free, 0);
    let small = disk(&a);
    assert_eq!(a.press(&never).unwrap(), 0);
    let again = dir.join("again.jsonl");
    fs::copy(&logs[2], &again).unwrap();
    a.sync(&[chat(&again)], &never).unwrap();
    assert_eq!(disk(&a), small);
    for (n, log) in logs.iter().enumerate() {
        add(log, &lines(90_000 + n, 90_002 + n));
        a.sync(&[chat(log)], &never).unwrap();
        assert_eq!(a.get(n as i64 + 1).unwrap().unwrap().1, fs::read(log).unwrap());
        assert_eq!(a.find(&format!("pelican{n}"), 5, &never).unwrap()[0].doc, n as i64 + 1);
    }
    assert_eq!(a.get(7).unwrap().unwrap().1, fs::read(&again).unwrap());
    a.copy_to(&dir.join("new")).unwrap();
    let b = Archive::read(&dir.join("new")).unwrap().unwrap();
    assert_eq!(b.get(3).unwrap().unwrap().1, fs::read(&logs[2]).unwrap());
}

#[test]
fn a_damaged_pack_is_reported_and_not_handed_out() {
    let dir = temp("damage");
    let mut a = Archive::open(&dir.join("kept")).unwrap();
    a.sizes = Sizes { block: 64 << 10, pack: 128 << 10 };
    let log = dir.join("s.jsonl");
    add(&log, &lines(0, 9000));
    a.sync(&[chat(&log)], &never).unwrap();
    assert!(a.press(&never).unwrap() > 0);
    a.db.execute("UPDATE pack SET data=substr(data, 1, length(data) / 2)", []).unwrap();
    assert!(a.get(1).is_err());
}

#[test]
fn a_copy_elsewhere_holds_the_same() {
    let dir = temp("move");
    let out = dir.join("r.txt");
    fs::write(&out, "kept text\n").unwrap();
    let a = Archive::open(&dir.join("kept")).unwrap();
    a.sync(&[file(&out)], &never).unwrap();
    a.copy_to(&dir.join("new")).unwrap();
    let b = Archive::read(&dir.join("new")).unwrap().unwrap();
    assert_eq!(b.get(1).unwrap().unwrap().1, b"kept text\n");
    assert!(a.copy_to(&dir.join("new")).is_err());
}
