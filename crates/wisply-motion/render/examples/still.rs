//! Renders one frame of a project to PNG: `cargo run --example still -- project.motion.json 1.5 out.png`
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let path = std::path::Path::new(&a[1]);
    let p = motion_core::Project::load(path)?;
    let base = path.parent().unwrap_or(std::path::Path::new("."));
    let mut r = motion_render::Renderer::new(base, Default::default())?;
    r.frame_png(&p, a[2].parse()?, std::path::Path::new(&a[3]))?;
    for w in &r.warnings {
        eprintln!("warning: {w}");
    }
    Ok(())
}
