//! Real GPU tests. They skip themselves when there is no GPU adapter or no
//! ffmpeg (CI without a GPU still runs the CPU tests of the other crates).

use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

use motion_core::Project;
use motion_media::{EncodeOptions, proc};
use motion_render::gpu::{Gpu, IDLE_FRAMES, RGBA, TexPool};
use motion_render::{Cancelled, ExportOptions, Exporter, RenderOptions, Renderer, export};

/// One GPU test at a time: software Vulkan (lavapipe in CI) can crash when
/// several devices are created in parallel.
fn gpu_lock() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock().unwrap_or_else(|e| e.into_inner())
}

fn renderer(base: &Path) -> Option<Renderer> {
    match Renderer::new(base, RenderOptions { lookahead: 0.0, ..Default::default() }) {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("skipped: no GPU ({e:#})");
            None
        }
    }
}

fn have_ffmpeg() -> bool {
    Command::new(proc::ffmpeg_path()).arg("-version").output().is_ok_and(|o| o.status.success())
}

fn px(data: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [data[i], data[i + 1], data[i + 2], data[i + 3]]
}

fn near(a: [u8; 4], b: [u8; 4], tol: i32) -> bool {
    a.iter().zip(b).all(|(x, y)| (*x as i32 - y as i32).abs() <= tol)
}

fn project(json: &str) -> Project {
    let mut p = Project::from_json(json).unwrap();
    p.normalize();
    p
}

#[test]
fn colors_blend_and_transform() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let p = project(
        r##"{"settings":{"width":64,"height":36,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":2,"color":"#ff0000"}]},
          {"id":"v2","kind":"video","clips":[{"start":0,"duration":2,"color":"#0000ff",
             "transform":{"scale":0.5,"opacity":0.5}}]}]}"##,
    );
    let (w, h, data) = r.frame_rgba(&p, 0.5).unwrap();
    assert_eq!((w, h), (64, 36));
    assert!(near(px(&data, w, 1, 1), [255, 0, 0, 255], 2), "corner {:?}", px(&data, w, 1, 1));
    let c = px(&data, w, 32, 18);
    assert!(near(c, [128, 0, 128, 255], 3), "center {c:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn text_and_effects_draw() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let p = project(
        r##"{"settings":{"width":320,"height":180,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":2,
             "text":{"content":"HELLO","size":60,"outline":"#000000","outline_width":4},
             "effects":[{"plugin":"glow","params":{"intensity":1.0}},{"plugin":"shake"}]}]}]}"##,
    );
    let (w, h, data) = r.frame_rgba(&p, 0.3).unwrap();
    let bright = data.as_chunks::<4>().0.iter().filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200).count();
    assert!(bright > 300, "text missing: {bright} white pixels");
    assert!(near(px(&data, w, 2, h - 2), [0, 0, 0, 255], 2));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn pack_i420_levels_odd_half_height() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    // 38 / 2 = 19 chroma rows: the case that breaks naive packing (like 1350).
    let p = project(
        r##"{"settings":{"width":64,"height":38,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":1,"color":"#ffffff",
             "transform":{"crop":[0.5,0,0,0]}}]}]}"##,
    );
    let f = r.frame_i420(&p, 0.0).unwrap();
    let (w, h) = (64usize, 38usize);
    assert_eq!(f.len(), w * h * 3 / 2);
    assert!((f[0] as i32 - 16).abs() <= 1, "black Y {}", f[0]);
    assert!((f[w - 1] as i32 - 235).abs() <= 1, "white Y {}", f[w - 1]);
    let u = &f[w * h..w * h + w * h / 4];
    assert!(u.iter().all(|&v| (v as i32 - 128).abs() <= 1), "grey has no chroma");
    let last_row = &f[(h - 1) * w..h * w];
    assert!((last_row[w - 1] as i32 - 235).abs() <= 1);
}

#[test]
fn export_video_with_transition_and_audio() {
    let _gpu = gpu_lock();
    if !have_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    if renderer(dir.path()).is_none() {
        return;
    }
    let src = dir.path().join("in.mp4");
    let ok = proc::ffmpeg()
        .args(["-y", "-f", "lavfi", "-i", "testsrc2=s=320x240:r=30:d=3", "-f", "lavfi", "-i", "sine=f=440:d=3"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest"])
        .arg(&src)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let p = project(
        r##"{"settings":{"width":360,"height":640,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[
            {"start":0,"duration":1,"src":"in.mp4","transform":{"fit":"cover"}},
            {"start":1,"duration":1,"src":"in.mp4","in":1.5,
             "transition":{"plugin":"whip","duration":0.4},
             "effects":[{"plugin":"grade","params":{"saturation":1.4}}]}]},
          {"id":"v2","kind":"video","clips":[{"start":0.2,"duration":1.5,
             "text":{"content":"wisply-motion","size":48,"outline":"#000000","outline_width":3}}]}]}"##,
    );
    let out = dir.path().join("out.mp4");
    let opts = ExportOptions { encode: EncodeOptions { hardware: false, ..Default::default() }, ..Default::default() };
    let mut calls = 0;
    let rep = export(&p, dir.path(), &out, &opts, &mut |_| {
        calls += 1;
        true
    })
    .unwrap();
    assert_eq!(rep.frames, 60);
    assert!(calls >= 60);
    assert!(rep.audio, "audio track missing");
    assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
    let info = motion_media::probe(&out).unwrap();
    assert_eq!((info.width, info.height), (360, 640));
    assert!(info.has_audio);
    assert!((info.duration - 2.0).abs() < 0.1, "duration {}", info.duration);
    eprintln!("export: {:.1} fps, {:.2}x realtime, {} on {}", rep.fps, rep.realtime, rep.encoder, rep.gpu);
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".fw-"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left behind");
}

/// Every frame of a video in grey. ffmpeg leaves frames out or doubles them
/// when their times are wrong.
fn frames_of(video: &Path, (w, h): (usize, usize)) -> Vec<Vec<u8>> {
    let o = proc::ffmpeg().arg("-i").arg(video).args(["-f", "rawvideo", "-pix_fmt", "gray", "-"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    o.stdout.chunks(w * h).map(Vec::from).collect()
}

/// Start and end of the white part of the middle row.
fn white(frame: &[u8], w: usize) -> (f64, f64) {
    let middle = frame.len() / w / 2;
    let row = &frame[middle * w..][..w];
    let first = row.iter().position(|v| *v > 127).unwrap_or(0);
    let last = row.iter().rposition(|v| *v > 127).map_or(0, |x| x + 1);
    (first as f64, last as f64)
}

fn in_software() -> ExportOptions {
    ExportOptions { encode: EncodeOptions { hardware: false, ..Default::default() }, ..Default::default() }
}

/// Files that exports in `base` have left, except for what they know about
/// their videos.
fn left_over(base: &Path) -> Vec<String> {
    let drafts = std::fs::read_dir(base.join(".wisply-motion/export")).unwrap();
    let dirs = drafts.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    dirs.chain([base.to_path_buf()])
        .flat_map(|dir| std::fs::read_dir(dir).unwrap().flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".fw-") || n.ends_with(".nut") || n.starts_with("sound"))
        .collect()
}

#[test]
fn a_stopped_export_goes_on_where_it_was() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    if !have_ffmpeg() || renderer(dir.path()).is_none() {
        eprintln!("skipped: no ffmpeg or no GPU");
        return;
    }
    let p = project(
        r##"{"settings":{"width":320,"height":180,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":3,"color":"#ffffff",
             "motion_blur":false,"transform":{"scale":0.1,"x":[{"t":0,"v":-120},{"t":3,"v":120}]}}]}]}"##,
    );
    // Also with the hardware encoder, where there is one.
    for (name, opts) in [("a.mp4", in_software()), ("b.mp4", Default::default())] {
        let out = dir.path().join(name);
        for stop in [40, 55] {
            let e = export(&p, dir.path(), &out, &opts, &mut |p| p.done < stop).expect_err("it was cancelled");
            assert!(e.is::<Cancelled>(), "{e:#}");
            assert!(!out.exists(), "a video that is not done");
        }
        let mut first = None;
        let rep = export(&p, dir.path(), &out, &opts, &mut |p| {
            first.get_or_insert(p.done);
            true
        })
        .unwrap();
        assert_eq!((rep.frames, rep.resumed, first), (90, Some(55), Some(55)));
        let frames = frames_of(&out, (320, 180));
        assert_eq!(frames.len(), 90, "{}", rep.encoder);
        for (i, frame) in frames.iter().enumerate() {
            let at = 24.0 + i as f64 * 240.0 / 90.0;
            let (start, end) = white(frame, 320);
            assert!(
                (start - at).abs() <= 1.5 && (end - at - 32.0).abs() <= 1.5,
                "{}: frame {i} shows {start} to {end}, not {at}",
                rep.encoder
            );
        }
        assert_eq!(left_over(dir.path()), [""; 0]);
    }
}

/// A page can depend on all frames it has seen, so a page that goes on has
/// to see them again.
#[test]
fn a_stopped_export_goes_on_in_the_middle_of_a_page() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let browser = motion_media::html::find_browser();
    if browser.is_none() || !have_ffmpeg() || renderer(dir.path()).is_none() {
        eprintln!("skipped: no browser, no ffmpeg or no GPU");
        return;
    }
    std::fs::write(
        dir.path().join("page.html"),
        "<!doctype html><style>body{margin:0}</style><body>\
         <div id='r' style='height:100vh;width:0;background:#fff'></div><script>\
         const seen = new Set(); fwSeek = (t) => {\
         seen.add(Math.round(t * 30)); r.style.width = seen.size * 4 + 'px' }</script>",
    )
    .unwrap();
    // The page starts with frame 10.
    let p = project(
        r##"{"settings":{"width":320,"height":180,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0.33333333,"duration":1.66666667,"src":"page.html"}]}]}"##,
    );
    let (out, opts) = (dir.path().join("out.mp4"), in_software());
    let e = export(&p, dir.path(), &out, &opts, &mut |p| p.done < 35).expect_err("cancelled");
    assert!(e.is::<Cancelled>(), "{e:#}");
    let rep = export(&p, dir.path(), &out, &opts, &mut |_| true).unwrap();
    assert_eq!((rep.frames, rep.resumed), (60, Some(35)));
    eprintln!("warnings: {:?}", rep.warnings);
    let frames = frames_of(&out, (320, 180));
    assert_eq!(frames.len(), 60);
    for (i, frame) in frames.iter().enumerate() {
        let seen = (i as f64 - 9.0).max(0.0);
        let (_, end) = white(frame, 320);
        assert!((end - seen * 4.0).abs() <= 1.0, "frame {i}: {end}");
    }
}

/// Saves a grey picture.
fn picture(file: &Path, grey: u8) {
    let pixels = [grey, grey, grey, 255].repeat(64);
    motion_render::write_png(file, 8, 8, &pixels).unwrap();
}

const PICTURE: &str = r##"{"settings":{"width":320,"height":180,"fps":30},"tracks":[
    {"id":"v1","kind":"video","clips":[{"start":0,"duration":0.5,"src":"pic.png",
     "transform":{"fit":"cover"}}]}]}"##;

#[test]
fn a_video_is_rendered_again_only_when_something_is_new() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    if !have_ffmpeg() || renderer(dir.path()).is_none() {
        eprintln!("skipped: no ffmpeg or no GPU");
        return;
    }
    let (out, pic) = (dir.path().join("out.mp4"), dir.path().join("pic.png"));
    let mut p = project(PICTURE);
    let mut opts = in_software();
    // Exports, and tells whether the video was left as it is.
    let run = |p: &Project, opts: &ExportOptions| {
        let rep = export(p, dir.path(), &out, opts, &mut |_| true).unwrap();
        assert!(rep.warnings.is_empty(), "{:?}", rep.warnings);
        let frames = frames_of(&out, (320, 180));
        assert_eq!(frames.len() as u64, rep.frames);
        (rep.unchanged, white(&frames[0], 320) == (0.0, 320.0))
    };
    picture(&pic, 0);
    assert_eq!(run(&p, &opts), (false, false));
    assert_eq!(run(&p, &opts), (true, false));
    picture(&pic, 255);
    assert_eq!(run(&p, &opts), (false, true), "another picture");
    assert_eq!(run(&p, &opts), (true, true));
    p.tracks[0].clips[0].duration = 1.0;
    assert_eq!(run(&p, &opts), (false, true), "a longer clip");
    opts.encode.quality = 30;
    assert_eq!(run(&p, &opts), (false, true), "another quality");
    opts.fresh = true;
    assert_eq!(run(&p, &opts), (false, true), "asked for");
    opts.fresh = false;
    assert_eq!(run(&p, &opts), (true, true));
    std::fs::remove_file(&out).unwrap();
    assert_eq!(run(&p, &opts), (false, true), "the video was deleted");
    std::fs::write(&out, "something else").unwrap();
    assert_eq!(run(&p, &opts), (false, true), "it is another file now");
    assert_eq!(left_over(dir.path()), [""; 0]);
}

#[test]
fn one_exporter_makes_different_videos() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    if !have_ffmpeg() || renderer(dir.path()).is_none() {
        eprintln!("skipped: no ffmpeg or no GPU");
        return;
    }
    let mut exporter = Exporter::default();
    // The pictures have the same name in every folder; the last one is the
    // first folder again, with a picture that is new.
    for (folder, (w, h), grey) in [("a", (320, 180), 255), ("b", (180, 320), 0), ("a", (320, 180), 0)] {
        let base = dir.path().join(folder);
        picture(&base.join("pic.png"), grey);
        let mut p = project(PICTURE);
        (p.settings.width, p.settings.height) = (w, h);
        let out = base.join("out.mp4");
        let rep = exporter.export(&p, &base, &out, &in_software(), &mut |_| true).unwrap();
        assert_eq!((rep.width, rep.height, rep.unchanged), (w, h, false));
        let w = w as usize;
        let frames = frames_of(&out, (w, h as usize));
        assert_eq!(frames.len(), 15);
        let wide = if grey > 127 { w as f64 } else { 0.0 };
        for frame in &frames {
            assert_eq!(white(frame, w), (0.0, wide), "folder {folder}");
        }
    }
}

#[test]
fn export_masters_audio_to_the_loudness_target() {
    let _gpu = gpu_lock();
    if !have_ffmpeg() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    if renderer(dir.path()).is_none() {
        return;
    }
    // 3 s of a quiet tone with a loud click every half second.
    let rate = 48_000;
    let samples: Vec<f32> = (0..rate * 3)
        .flat_map(|i| {
            let t = i as f32 / rate as f32;
            let click = if i % (rate / 2) < 96 { 0.7 } else { 0.0 };
            let v = 0.06 * (std::f32::consts::TAU * 330.0 * t).sin() + click;
            [v, v]
        })
        .collect();
    motion_media::sfx::write_wav(&dir.path().join("mix.wav"), &samples, rate as u32).unwrap();
    let mut p = project(
        r##"{"settings":{"width":160,"height":90,"fps":30,"loudness":-14},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":3,"color":"#203040"}]},
          {"id":"a1","kind":"audio","clips":[{"start":0,"duration":3,"src":"mix.wav"}]}]}"##,
    );
    let opts = ExportOptions { encode: EncodeOptions { hardware: false, ..Default::default() }, ..Default::default() };
    let out = dir.path().join("loud.mp4");
    let rep = export(&p, dir.path(), &out, &opts, &mut |_| true).unwrap();
    let m = rep.loudness.expect("a loudness report");
    assert!((m.output.lufs.unwrap() + 14.0).abs() < 0.5, "{m:?}");
    assert!(m.output.true_peak.unwrap() <= -1.3, "{m:?}");
    let file = motion_media::measure_file(&out).unwrap();
    assert!((file.lufs.unwrap() + 14.0).abs() < 0.5, "{file:?}");
    assert!(file.true_peak.unwrap() <= -1.3, "{file:?}");
    // No target: no report, the mix goes out as it is.
    p.settings.loudness = None;
    let plain = dir.path().join("plain.mp4");
    let rep = export(&p, dir.path(), &plain, &opts, &mut |_| true).unwrap();
    assert!(rep.audio && rep.loudness.is_none());
    let quiet = motion_media::measure_file(&plain).unwrap();
    assert!(quiet.lufs.unwrap() < -20.0, "{quiet:?}");
}

#[test]
fn in_out_and_loop_animations_move_the_clip() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let p = project(
        r##"{"settings":{"width":64,"height":36,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":4,"color":"#ff0000"}]},
          {"id":"v2","kind":"video","clips":[{"start":0,"duration":4,"color":"#0000ff",
             "transform":{"scale":0.5},
             "animate":{"in":{"preset":"slide_left","duration":1},
                        "out":{"preset":"blur","duration":1},
                        "loop":{"preset":"pulse"}}}]}]}"##,
    );
    let center = |r: &mut Renderer, t| {
        let (w, _, data) = r.frame_rgba(&p, t).unwrap();
        px(&data, w, 32, 18)
    };
    let c = center(&mut r, 0.0);
    assert!(near(c, [255, 0, 0, 255], 2), "still off screen at 0 s: {c:?}");
    let c = center(&mut r, 2.0);
    assert!(near(c, [0, 0, 255, 255], 2), "in place at 2 s: {c:?}");
    let c = center(&mut r, 3.97);
    assert!(c[0] > 150, "faded out at the end: {c:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn karaoke_text_renders_highlight() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let p = project(
        r##"{"settings":{"width":320,"height":180,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":2,
             "text":{"content":"HEY YOU","size":60,
                     "anim":{"style":"karaoke","times":[0,1]}}}]}]}"##,
    );
    let yellow = |r: &mut Renderer, t| {
        let (_, _, data) = r.frame_rgba(&p, t).unwrap();
        data.as_chunks::<4>().0.iter().filter(|p| p[0] > 200 && p[1] > 150 && p[2] < 80).count()
    };
    assert!(yellow(&mut r, 0.5) > 100);
    assert!(yellow(&mut r, 1.5) > 100);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

/// Background colour `bg` with one full-frame colour clip on top using
/// `blend`; returns the centre pixel.
fn blended(r: &mut Renderer, bg: &str, top: &str, blend: &str) -> [u8; 4] {
    let p = project(&format!(
        r##"{{"settings":{{"width":32,"height":18,"fps":30}},"tracks":[
          {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":1,"color":"{bg}"}}]}},
          {{"id":"v2","kind":"video","clips":[{{"start":0,"duration":1,"color":"{top}","blend":"{blend}"}}]}}]}}"##
    ));
    let (w, _, data) = r.frame_rgba(&p, 0.5).unwrap();
    px(&data, w, 16, 9)
}

#[test]
fn blend_modes_mix_with_the_canvas() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let bg = "#804020";
    let cases = [
        ("difference", "#ffffff", [127, 191, 223, 255]),
        ("exclusion", "#ffffff", [127, 191, 223, 255]),
        ("darken", "#606060", [96, 64, 32, 255]),
        ("lighten", "#606060", [128, 96, 96, 255]),
        ("hard_light", "#000000", [0, 0, 0, 255]),
        ("color_dodge", "#000000", [128, 64, 32, 255]),
        ("color_burn", "#ffffff", [128, 64, 32, 255]),
        ("overlay", "#ffffff", [255, 129, 65, 255]),
        ("soft_light", "#808080", [128, 64, 32, 255]),
    ];
    for (mode, top, want) in cases {
        let got = blended(&mut r, bg, top, mode);
        assert!(near(got, want, 3), "{mode}: {got:?} want {want:?}");
    }
    // The old fixed-function modes still work next to the shader ones.
    assert!(near(blended(&mut r, bg, "#ffffff", "multiply"), [128, 64, 32, 255], 2));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn mask_and_keys_cut_out_the_layer() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let on_red = |fx: &str, color: &str| {
        project(&format!(
            r##"{{"settings":{{"width":64,"height":36,"fps":30}},"tracks":[
              {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":1,"color":"#ff0000"}}]}},
              {{"id":"v2","kind":"video","clips":[{{"start":0,"duration":1,"color":"{color}","effects":[{fx}]}}]}}]}}"##
        ))
    };
    let red = [255, 0, 0, 255];
    // Green screen keyed out: red shows through.
    let (w, _, d) = r.frame_rgba(&on_red(r#"{"plugin":"chroma_key"}"#, "#00ff00"), 0.5).unwrap();
    assert!(near(px(&d, w, 32, 18), red, 3), "green {:?}", px(&d, w, 32, 18));
    // A skin tone stays.
    let (w, _, d) = r.frame_rgba(&on_red(r#"{"plugin":"chroma_key"}"#, "#e0a080"), 0.5).unwrap();
    assert!(near(px(&d, w, 32, 18), [224, 160, 128, 255], 4), "skin {:?}", px(&d, w, 32, 18));
    // Black keyed out by luma.
    let (w, _, d) = r.frame_rgba(&on_red(r#"{"plugin":"luma_key"}"#, "#000000"), 0.5).unwrap();
    assert!(near(px(&d, w, 32, 18), red, 3));
    // Ellipse mask: blue inside, red in the corner; inverted the other way.
    let mask = r#"{"plugin":"mask","params":{"shape":1,"width":0.5,"height":0.5}}"#;
    let (w, _, d) = r.frame_rgba(&on_red(mask, "#0000ff"), 0.5).unwrap();
    assert!(near(px(&d, w, 32, 18), [0, 0, 255, 255], 3));
    assert!(near(px(&d, w, 2, 2), red, 3));
    let inv = r#"{"plugin":"mask","params":{"shape":1,"width":0.5,"height":0.5,"invert":1}}"#;
    let (w, _, d) = r.frame_rgba(&on_red(inv, "#0000ff"), 0.5).unwrap();
    assert!(near(px(&d, w, 32, 18), red, 3));
    assert!(near(px(&d, w, 2, 2), [0, 0, 255, 255], 3));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn motion_blur_smears_fast_moves_only() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    // A 40x10 white bar crossing the canvas at 3000 px/s: 50 px per
    // 180-degree shutter at 30 fps.
    let json = |settings: &str, clip: &str| {
        project(&format!(
            r##"{{"settings":{{"width":400,"height":100,"fps":30{settings}}},"tracks":[
              {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":1,"color":"#ffffff"{clip},
                 "transform":{{"scale":0.1,"x":[{{"t":0,"v":-600}},{{"t":0.4,"v":600}}]}}}}]}}]}}"##
        ))
    };
    let probe = |r: &mut Renderer, p: &Project| {
        let (w, _, data) = r.frame_rgba(p, 0.2).unwrap();
        (px(&data, w, 200, 50)[0], px(&data, w, 230, 50)[0])
    };
    let (mid, trail) = probe(&mut r, &json("", ""));
    assert!((185..=225).contains(&mid), "centre covered 80% of the shutter: {mid}");
    assert!((45..=110).contains(&trail), "smear past the edge: {trail}");
    let sharp = [json(r#","motion_blur":{"on":false}"#, ""), json("", r#","motion_blur":false"#)];
    for p in &sharp {
        assert_eq!(probe(&mut r, p), (255, 0), "no blur when switched off");
    }
    let still = project(
        r##"{"settings":{"width":400,"height":100,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[{"start":0,"duration":1,"color":"#ffffff",
             "transform":{"scale":0.1}}]}]}"##,
    );
    assert_eq!(probe(&mut r, &still), (255, 0), "still clips stay sharp");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

/// Draws one shape clip on a black 200 x 200 canvas (shape centre at
/// 100,100 unless `clip` moves it); None without a GPU.
fn draw_shape(shape: &str, clip: &str) -> Option<Vec<u8>> {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let mut r = renderer(dir.path())?;
    let p = project(&format!(
        r#"{{"settings":{{"width":200,"height":200,"fps":30}},"tracks":[
          {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":2,"shape":{shape}{clip}}}]}}]}}"#
    ));
    let (w, h, data) = r.frame_rgba(&p, 0.5).unwrap();
    assert_eq!((w, h), (200, 200));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    Some(data)
}

/// Checks canvas pixels `(x, y, colour)`.
fn expect(data: &[u8], spots: &[(u32, u32, [u8; 4])]) {
    for &(x, y, want) in spots {
        let got = px(data, 200, x, y);
        assert!(near(got, want, 8), "pixel ({x},{y}) is {got:?}, expected {want:?}");
    }
}

#[test]
fn shape_rounded_rect_cuts_its_corners() {
    let Some(data) = draw_shape(r##"{"kind":"rect","width":120,"height":80,"radius":30,"fill":"#ff0000"}"##, "") else {
        return;
    };
    // Box 40..160 x 60..140; the round corner leaves its exact corner empty.
    expect(
        &data,
        &[
            (100, 100, RED),
            (100, 62, RED),
            (42, 100, RED),
            (50, 70, RED),
            (40, 60, BLACK),
            (43, 63, BLACK),
            (100, 57, BLACK),
            (163, 100, BLACK),
        ],
    );
}

#[test]
fn shape_ellipse_fills_its_box() {
    let Some(data) = draw_shape(r#"{"kind":"ellipse","width":160,"height":80}"#, "") else {
        return;
    };
    expect(
        &data,
        &[
            (100, 100, WHITE),
            (175, 100, WHITE),
            (170, 105, WHITE),
            (100, 65, WHITE),
            (100, 55, BLACK),
            (160, 130, BLACK),
            (25, 140, BLACK),
        ],
    );
}

#[test]
fn shape_trim_end_draws_half_the_outline() {
    // Path starts at 12 o'clock and runs clockwise: the right half shows.
    let Some(data) = draw_shape(
        r##"{"kind":"ellipse","width":120,"height":120,"fill":"none","stroke":"#ffffff",
            "stroke_width":10,"trim_end":0.5}"##,
        "",
    ) else {
        return;
    };
    expect(
        &data,
        &[
            (160, 100, WHITE),
            (142, 58, WHITE),
            (142, 141, WHITE),
            (40, 100, BLACK),
            (58, 142, BLACK),
            (58, 58, BLACK),
            (100, 100, BLACK),
        ],
    );
}

#[test]
fn shape_dashes_alternate_along_the_outline() {
    // Top edge at y = 50; dashes of 20 px start at the top centre (x = 100)
    // and run right, so x 100..120 is on, 120..140 off, 140..160 on.
    let Some(data) = draw_shape(
        r##"{"kind":"rect","width":160,"height":100,"fill":"none","stroke":"#ffffff",
            "stroke_width":6,"dash":[20,20]}"##,
        "",
    ) else {
        return;
    };
    expect(
        &data,
        &[(110, 50, WHITE), (130, 50, BLACK), (150, 50, WHITE), (90, 50, BLACK), (70, 50, WHITE), (100, 100, BLACK)],
    );
}

#[test]
fn shape_linear_gradient_runs_left_to_right() {
    let Some(data) = draw_shape(r##"{"kind":"rect","width":160,"height":100,"fill":"linear(#ff0000,#0000ff)"}"##, "")
    else {
        return;
    };
    let (left, right) = (px(&data, 200, 30, 100), px(&data, 200, 170, 100));
    assert!(left[0] > 220 && left[2] < 35, "left {left:?}");
    assert!(right[2] > 220 && right[0] < 35, "right {right:?}");
    let mid = px(&data, 200, 100, 100);
    assert!(near(mid, [128, 0, 128, 255], 6), "middle {mid:?}");
}

#[test]
fn shape_pie_fills_only_its_slice() {
    // trim_end 0.25: from 12 o'clock to 3 o'clock.
    let Some(data) = draw_shape(r#"{"kind":"pie","width":120,"height":120,"trim_end":0.25}"#, "") else {
        return;
    };
    expect(
        &data,
        &[
            (130, 70, WHITE),
            (102, 60, WHITE),
            (140, 98, WHITE),
            (97, 60, BLACK),
            (140, 103, BLACK),
            (70, 70, BLACK),
            (70, 130, BLACK),
            (130, 130, BLACK),
        ],
    );
}

#[test]
fn shape_star_leaves_gaps_between_tips() {
    let Some(data) = draw_shape(r#"{"kind":"star","width":160,"height":160,"points":5,"inner":0.45}"#, "") else {
        return;
    };
    // Tips every 72 degrees from 12 o'clock; inner corners at 36 degrees.
    expect(
        &data,
        &[(100, 100, WHITE), (100, 40, WHITE), (100, 30, WHITE), (135, 51, BLACK), (65, 51, BLACK), (100, 150, BLACK)],
    );
}

#[test]
fn shape_line_crosses_its_box() {
    // No stroke paint: the line takes the fill.
    let Some(data) = draw_shape(r##"{"kind":"line","width":160,"height":0,"stroke_width":10,"fill":"#00ff00"}"##, "")
    else {
        return;
    };
    expect(
        &data,
        &[
            (100, 100, GREEN),
            (25, 100, GREEN),
            (174, 96, GREEN),
            (15, 100, BLACK),
            (185, 100, BLACK),
            (100, 107, BLACK),
            (100, 92, BLACK),
        ],
    );
}

#[test]
fn shape_follows_transform() {
    // 40 x 40 drawn at 2x scale, moved 50 px right: covers 110..190 x
    // 60..140; turned 45 degrees its corners fall outside that square.
    let Some(data) = draw_shape(
        r##"{"kind":"rect","width":40,"height":40,"fill":"#ff0000"}"##,
        r#","transform":{"x":50,"scale":2}"#,
    ) else {
        return;
    };
    expect(
        &data,
        &[(150, 100, RED), (112, 62, RED), (187, 137, RED), (107, 100, BLACK), (193, 100, BLACK), (50, 100, BLACK)],
    );
    let Some(data) = draw_shape(
        r##"{"kind":"rect","width":40,"height":40,"fill":"#ff0000"}"##,
        r#","transform":{"x":50,"scale":2,"rotation":45}"#,
    ) else {
        return;
    };
    expect(&data, &[(150, 100, RED), (150, 47, RED), (112, 62, BLACK), (187, 137, BLACK)]);
}

#[test]
fn shape_thin_ellipse_keeps_its_whole_outline() {
    // Flat, then ten times wider than the canvas: either way the outline is
    // a band over y 97..=102 round the long axis, with nothing beside it.
    let cases = [
        (
            r##"{"kind":"ellipse","width":160,"height":0,"fill":"none","stroke":"#ffffff",
                "stroke_width":6}"##,
            20..180,
        ),
        (
            r##"{"kind":"ellipse","width":1920,"height":0.5,"fill":"none","stroke":"#ffffff",
                "stroke_width":6}"##,
            0..200,
        ),
    ];
    for (shape, xs) in cases {
        let Some(data) = draw_shape(shape, "") else {
            return;
        };
        for x in xs {
            let band = (97..=102).map(|y| (x, y, WHITE));
            let spots: Vec<_> = band.chain([(x, 95, BLACK), (x, 104, BLACK)]).collect();
            expect(&data, &spots);
        }
    }
}

#[test]
fn shape_shown_below_its_texture_size_keeps_smooth_edges() {
    // Scale keys up to 4 give a 4x texture, but at t 0.5 the clip still
    // shows at scale 1: its edge must match a disc drawn at its own size.
    let disc = r##"{"kind":"ellipse","width":120,"height":120,"fill":"#ffffff"}"##;
    let Some(plain) = draw_shape(disc, "") else {
        return;
    };
    let keys = r#","transform":{"scale":[{"t":1,"v":1},{"t":2,"v":4}]}"#;
    let Some(big) = draw_shape(disc, keys) else {
        return;
    };
    let worst = plain.chunks(4).zip(big.chunks(4)).map(|(a, b)| a[0].abs_diff(b[0])).max();
    assert!(worst <= Some(32), "edges differ by up to {worst:?}");
}

#[test]
fn texture_pool_reuses_busy_frames() {
    let _gpu = gpu_lock();
    let gpu = match Gpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skipped: no GPU ({e:#})");
            return;
        }
    };
    // 16 layers of one size plus 30 sizes: more than the pool used to keep.
    // Textures compare by identity, so sorted and deduped they form a set.
    let frame = |pool: &mut TexPool| {
        let mut got: Vec<_> = (0..16).map(|_| pool.take(&gpu, 64, 64, RGBA)).collect();
        got.extend((0..30).map(|i| pool.take(&gpu, 8 + 2 * i, 8, RGBA)));
        pool.end_frame();
        got.sort();
        got.dedup();
        got
    };
    let mut pool = TexPool::default();
    let first = frame(&mut pool);
    assert_eq!(first.len(), 46);
    assert_eq!(frame(&mut pool), first, "a steady frame must reuse");
    for _ in 0..IDLE_FRAMES {
        pool.end_frame();
    }
    let later = frame(&mut pool);
    assert!(later.iter().all(|t| !first.contains(t)), "idle sizes must be freed");
}

/// How many pixels pass `f`, and their mean x and y.
fn find(data: &[u8], w: u32, f: impl Fn(&[u8; 4]) -> bool) -> (usize, f64, f64) {
    let (mut n, mut sx, mut sy) = (0, 0.0, 0.0);
    for (i, p) in data.as_chunks::<4>().0.iter().enumerate() {
        if f(p) {
            n += 1;
            sx += (i as u32 % w) as f64;
            sy += (i as u32 / w) as f64;
        }
    }
    let k = n.max(1) as f64;
    (n, sx / k, sy / k)
}

/// A text clip with extra style fields `look` over a black clip.
fn text_on_black(look: &str) -> Project {
    project(&format!(
        r##"{{"settings":{{"width":320,"height":180,"fps":30}},"tracks":[
          {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":2,"color":"#000000"}}]}},
          {{"id":"v2","kind":"video","clips":[{{"start":0,"duration":2,
             "text":{{"content":"HI THERE","size":60,{look}}}}}]}}]}}"##
    ))
}

#[test]
fn text_fill_shadow_and_glow_draw() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    // Red to blue from left to right over a hard green shadow.
    let p = text_on_black(r##""fill":"linear(#ff0000,#0000ff)","shadow":{"color":"#00ff00","x":8,"y":8,"blur":0}"##);
    let (w, _, data) = r.frame_rgba(&p, 0.5).unwrap();
    let red = find(&data, w, |p| p[0] > 150 && p[1] < 60 && p[2] < 100);
    let blue = find(&data, w, |p| p[2] > 150 && p[1] < 60 && p[0] < 100);
    assert!(red.0 > 100 && blue.0 > 100, "red {red:?} blue {blue:?}");
    assert!(red.1 + 40.0 < blue.1, "red left of blue: {red:?} {blue:?}");
    let letters = find(&data, w, |p| p[0] as u32 + p[2] as u32 > 200 && p[1] < 60);
    let green = find(&data, w, |p| p[1] > 150 && p[0] < 60 && p[2] < 60);
    assert!(green.0 > 100, "no shadow: {green:?}");
    assert!(
        green.1 > letters.1 + 3.0 && green.2 > letters.2 + 3.0,
        "shadow below and right: {green:?} letters {letters:?}"
    );
    // A magenta glow lights up the black around white letters.
    let p = text_on_black(r##""glow":{"color":"#ff00ff","radius":24,"strength":2}"##);
    let (w, _, data) = r.frame_rgba(&p, 0.5).unwrap();
    let white = find(&data, w, |p| p[0] > 200 && p[1] > 200 && p[2] > 200);
    let glow = find(&data, w, |p| p[0] > 40 && p[2] > 40 && p[1] < 30);
    assert!(white.0 > 300, "letters {white:?}");
    assert!(glow.0 > white.0, "glow {glow:?} letters {white:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn new_letter_motions_draw() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let white = |data: &[u8]| find(data, 320, |p| p[0] > 200 && p[1] > 200 && p[2] > 200).0;
    for motion in ["blur_in", "reveal", "wave", "glitch", "bounce"] {
        let p = project(&format!(
            r##"{{"settings":{{"width":320,"height":180,"fps":30}},"tracks":[
              {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":2,
                 "text":{{"content":"MOVE","size":60,"anim":{{"style":"{motion}","per":0.1}}}}}}]}}]}}"##
        ));
        let (_, _, early) = r.frame_rgba(&p, 0.1).unwrap();
        let (_, _, later) = r.frame_rgba(&p, 0.2).unwrap();
        let (_, _, end) = r.frame_rgba(&p, 1.9).unwrap();
        assert!(white(&end) > 300, "{motion}: text missing at the end");
        assert!(early != later && early != end, "{motion} does not move");
    }
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

/// Adds a test effect whose `effect(uv)` body is `body`.
fn add_effect(r: &mut Renderer, id: &str, body: &str) {
    let toml = format!("id = \"{id}\"\nkind = \"effect\"\n");
    let src = format!("fn effect(uv: vec2<f32>) -> vec4<f32> {{\n    {body}\n}}\n");
    let plugin = motion_plugins::Plugin::parse(&toml, src, format!("test:{id}")).unwrap();
    r.registry.plugins.insert(id.to_string(), plugin);
}

/// Paints the left half of a layer red and the right half blue.
const HALVES: &str = "if (uv.x < 0.5) { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
    return vec4<f32>(0.0, 0.0, 1.0, 1.0);";

/// One full-frame layer painted by the test effect `effect`, with the
/// transform fields `transform`, on a 320x180 black canvas.
fn painted(effect: &str, transform: &str) -> Project {
    project(&format!(
        r##"{{"settings":{{"width":320,"height":180,"fps":30}},"tracks":[
          {{"id":"v1","kind":"video","clips":[{{"start":0,"duration":2,"color":"#ffffff",
             "effects":[{{"plugin":"{effect}"}}],"transform":{{{transform}}}}}]}}]}}"##
    ))
}

/// `r`, `g`, `b`, `k` (black) or `?` for a pixel in between.
fn hue(p: [u8; 4]) -> char {
    match p {
        [r, g, b, _] if r > 200 && g < 50 && b < 50 => 'r',
        [r, g, b, _] if r < 50 && g > 200 && b < 50 => 'g',
        [r, g, b, _] if r < 50 && g < 50 && b > 200 => 'b',
        [r, g, b, _] if r < 50 && g < 50 && b < 50 => 'k',
        _ => '?',
    }
}

/// Hues of the pixels at `points` in the frame of `p` at 0.5 s.
fn hues(r: &mut Renderer, p: &Project, points: &[(u32, u32)]) -> String {
    let (w, _, d) = r.frame_rgba(p, 0.5).unwrap();
    points.iter().map(|&(x, y)| hue(px(&d, w, x, y))).collect()
}

#[test]
fn zooms_keep_the_anchor_in_place() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    add_effect(&mut r, "halves", HALVES);
    // The layer sits 80 px left, so its right edge is at x = 240 and red
    // meets blue (its centre) at x = 80.
    let points = [(40, 90), (236, 90), (244, 90)];
    let mut at = |transform: &str| hues(&mut r, &painted("halves", transform), &points);
    assert_eq!(at(r#""x":-80"#), "rbk");
    assert_eq!(
        at(r#""x":-80,"scale":2,"anchor_x":1,"anchor_y":0.5"#),
        "bbk",
        "the right edge stays while the centre moves out left"
    );
    assert_eq!(at(r#""x":-80,"scale":2"#), "rbb", "no anchor: grows both ways");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn rotation_turns_around_the_anchor() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    add_effect(&mut r, "halves", HALVES);
    // Anchor on the right edge midpoint, which sits at the canvas centre
    // (160, 90). A quarter turn clockwise swings the layer up above it.
    let points = [(156, 86), (100, 90), (160, 30), (175, 70)];
    let base = r#""x":-160,"scale":0.25,"anchor_x":1,"anchor_y":0.5"#;
    let flat = hues(&mut r, &painted("halves", base), &points);
    assert_eq!(flat, "brkk");
    let turned = format!(r#"{base},"rotation":90"#);
    let turned = hues(&mut r, &painted("halves", &turned), &points);
    assert_eq!(turned, "bkrb", "blue still touches the anchor");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn shake_moves_the_frame_only_while_it_runs() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    add_effect(&mut r, "ramp", "return vec4<f32>(uv.x, uv.y, 0.5, 1.0);");
    let still = painted("ramp", "");
    let zero = painted("ramp", r#""shake":[{"t":0,"v":0},{"t":2,"v":0}],"shake_speed":30,"shake_rotation":5"#);
    let hit = painted(
        "ramp",
        r#""shake":[{"t":0,"v":0,"ease":"hold"},{"t":0.4,"v":0},
            {"t":0.5,"v":0.015,"ease":"out"},{"t":0.85,"v":0}]"#,
    );
    let mut frame = |p: &Project, t: f64| r.frame_rgba(p, t).unwrap().2;
    for t in [0.2, 0.5, 1.0] {
        assert!(frame(&still, t) == frame(&zero, t), "zero shake moved {t}");
    }
    assert!(frame(&still, 0.2) == frame(&hit, 0.2), "moved before the hit");
    let (a, b) = (frame(&still, 0.5), frame(&hit, 0.5));
    let moved = a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|(x, y)| !near(**x, **y, 2)).count();
    assert!(moved > 320 * 180 / 4, "the hit moved only {moved} pixels");
    assert!(frame(&still, 1.0) == frame(&hit, 1.0), "did not settle");
}

#[test]
fn plugins_see_the_beat_and_the_bar() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    add_effect(&mut r, "pulse", "return vec4<f32>(fw.beat, fw.bar, 0.0, 1.0);");
    // The clip starts at 0.5, so its own time is not the timeline's.
    let p = project(
        r##"{"settings":{"width":64,"height":36,"fps":30},
          "markers":[{"t":0,"label":"downbeat"},{"t":1,"label":"beat"},
                     {"t":2,"label":"downbeat"},{"t":3,"label":"beat"}],
          "tracks":[{"id":"v1","kind":"video","clips":[{"start":0.5,"duration":3.5,
             "color":"#000000","effects":[{"plugin":"pulse"}]}]}]}"##,
    );
    let mut at = |p: &Project, t: f64| {
        let (w, _, d) = r.frame_rgba(p, t).unwrap();
        px(&d, w, 32, 18)
    };
    // beat: 3/4 and 1/2 through a beat; bar: 3/8 and 3/4 through the
    // two-beat bar; both 0 after the last marker of their kind.
    for (t, want) in [(0.75, [191, 96, 0, 255]), (1.5, [128, 191, 0, 255]), (3.5, [0, 0, 0, 255])] {
        let got = at(&p, t);
        assert!(near(got, want, 2), "at {t}: {got:?}, want {want:?}");
    }
    // A beat on frame 58 of a clip from 0.9 s: start + (t - start) lands
    // one ulp before the marker, which must not read as the end of the
    // beat before it.
    let on = 58.0 / 30.0;
    let p = project(&format!(
        r##"{{"settings":{{"width":64,"height":36,"fps":30}},
          "markers":[{{"t":0,"label":"beat"}},{{"t":{on},"label":"beat"}},{{"t":4,"label":"beat"}}],
          "tracks":[{{"id":"v1","kind":"video","clips":[{{"start":0.9,"duration":3,
             "color":"#000000","effects":[{{"plugin":"pulse"}}]}}]}}]}}"##
    ));
    assert!(0.9 + (on - 0.9) < on, "the case this test is about");
    let got = at(&p, on);
    assert!(near(got, [0, 0, 0, 255], 2), "on the beat: {got:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

/// Adds a test transition whose `transition(uv, progress)` body is `body`.
fn add_transition(r: &mut Renderer, id: &str, body: &str) {
    let toml = format!("id = \"{id}\"\nkind = \"transition\"\n");
    let src = format!("fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {{\n    {body}\n}}\n");
    let plugin = motion_plugins::Plugin::parse(&toml, src, format!("test:{id}")).unwrap();
    r.registry.plugins.insert(id.to_string(), plugin);
}

#[test]
fn transitions_see_the_beat_and_the_bar() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    add_transition(&mut r, "pulse", "return vec4<f32>(fw.beat, fw.bar, 0.0, 1.0);");
    // The transition runs from 1.5 to 2.5 s; its own time starts there.
    let p = project(
        r##"{"settings":{"width":64,"height":36,"fps":30},
          "markers":[{"t":0,"label":"downbeat"},{"t":1,"label":"beat"},
                     {"t":2,"label":"downbeat"},{"t":3,"label":"beat"},
                     {"t":4,"label":"downbeat"}],
          "tracks":[{"id":"v1","kind":"video","clips":[
            {"id":"a","start":0,"duration":2,"color":"#ffffff"},
            {"id":"b","start":2,"duration":2,"color":"#ffffff",
             "transition":{"plugin":"pulse","duration":1}}]}]}"##,
    );
    // beat: 3/4 and 1/4 through a beat; bar: 7/8 and 1/8 through a bar.
    for (t, want) in [(1.75, [191, 223, 0, 255]), (2.25, [64, 32, 0, 255])] {
        let (w, _, d) = r.frame_rgba(&p, t).unwrap();
        let got = px(&d, w, 32, 18);
        assert!(near(got, want, 2), "at {t}: {got:?}, want {want:?}");
    }
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn whip_mirrors_at_the_edges_instead_of_wrapping() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    add_effect(&mut r, "halves", HALVES);
    // The shader file in the repo, not the copy embedded at build time (a
    // target dir shared by several checkouts can hold another one's copy).
    let whip = Path::new(env!("CARGO_MANIFEST_DIR")).join("../effects/whip");
    let whip = motion_plugins::Plugin::load_dir(&whip).unwrap();
    r.registry.plugins.insert("whip".into(), whip);
    let p = project(
        r##"{"settings":{"width":320,"height":180,"fps":30},"tracks":[
          {"id":"v1","kind":"video","clips":[
            {"id":"a","start":0,"duration":2,"color":"#00ff00"},
            {"id":"b","start":2,"duration":2,"color":"#ffffff","effects":[{"plugin":"halves"}],
             "transition":{"plugin":"whip","duration":1,"params":{"blur":0.5}}}]}]}"##,
    );
    // 70% through, the red/blue clip swings in from the right with a wide
    // smear. Wrapped samples would bring its blue half round to the left
    // edge and its red half to the right edge.
    let (w, _, d) = r.frame_rgba(&p, 2.2).unwrap();
    let edges = [px(&d, w, 0, 90), px(&d, w, w - 1, 90)];
    assert_eq!(edges.map(hue), ['r', 'b'], "{edges:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}

#[test]
fn every_transition_starts_on_the_old_clip_and_ends_on_the_new_one() {
    let _gpu = gpu_lock();
    let dir = tempfile::tempdir().unwrap();
    let Some(mut r) = renderer(dir.path()) else {
        return;
    };
    let names: Vec<String> = motion_plugins::Registry::builtin()
        .plugins
        .values()
        .filter(|p| p.manifest.kind == motion_plugins::PluginKind::Transition)
        .map(|p| p.id().to_string())
        .collect();
    assert!(names.len() >= 32, "{}", names.len());
    let mut wrong = Vec::new();
    for name in &names {
        let p = project(&format!(
            r##"{{"settings":{{"width":64,"height":36,"fps":30}},"tracks":[
              {{"id":"v1","kind":"video","clips":[
                {{"start":0,"duration":2,"color":"#c83214"}},
                {{"start":2,"duration":2,"color":"#1446c8",
                  "transition":{{"plugin":"{name}","duration":1}}}}]}}]}}"##
        ));
        for (t, want) in [(1.5, [200, 50, 20, 255]), (2.4999, [20, 70, 200, 255])] {
            let (w, h, data) = r.frame_rgba(&p, t).unwrap();
            for (x, y) in [(1, 1), (w / 2, h / 2), (w - 2, h - 2), (w - 2, 1)] {
                let got = px(&data, w, x, y);
                if !near(got, want, 6) {
                    wrong.push(format!("{name} at {t} ({x},{y}): {got:?}, not {want:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
}
