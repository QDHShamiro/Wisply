//! The few lines `prove` prints, and the same as JSON.

use super::heat::short;
use super::mech::Class;
use super::print::{Options, Print, Spot, place};
use super::solid::{P3, sub};
use super::stand::Stand;
use super::stress::Stress;

#[derive(Default)]
pub struct Report {
    pub name: String,
    pub print: Option<Print>,
    pub options: Options,
    pub stand: Option<Stand>,
    pub stress: Option<Stress>,
    /// model point = scene point + shift
    pub shift: P3,
    pub heat: Option<String>,
    pub skipped: Vec<String>,
}

fn spot(s: &Spot) -> String {
    format!("{} at {}", s.part, place(s.at))
}

/// Every print problem as "what, where -> fix".
pub fn print_problems(p: &Print, o: &Options) -> Vec<String> {
    let mut out = Vec::new();
    if p.open_edges > 0 {
        let at = p.open_at.as_ref().map(spot).unwrap_or_default();
        out.push(format!("open surface, {} edges, {at} -> close the shape", p.open_edges));
    }
    if !p.fits {
        let [w, d, h] = p.size;
        let [bw, bd, bh] = o.bed;
        let mut long = [w, d, h];
        let mut bed = [bw, bd, bh];
        long.sort_by(f64::total_cmp);
        bed.sort_by(f64::total_cmp);
        let factor = (0..3).map(|i| bed[i] / long[i].max(1e-9)).fold(f64::INFINITY, f64::min);
        out.push(format!(
            "{} x {} x {} mm does not fit the bed {} x {} x {} -> scale {} or split it",
            short(w),
            short(d),
            short(h),
            short(bw),
            short(bd),
            short(bh),
            short((factor * 99.0).floor() / 100.0)
        ));
    }
    if let Some((t, at)) = p.wall.as_ref().filter(|w| w.0 < o.min_wall() - 0.005) {
        out.push(format!("wall {} mm, {} -> make it {} mm or more", short(*t), spot(at), short(o.min_wall())));
    }
    if let Some((g, other, at)) = p.gap.as_ref().filter(|g| g.0 < o.min_gap() - 0.005) {
        out.push(format!(
            "gap {} mm between {} and {other} at {} -> leave {} mm or they print as one",
            short(*g),
            at.part,
            place(at.at),
            short(o.min_gap())
        ));
    }
    for (h, at) in p.floating.iter().take(2) {
        out.push(format!(
            "{} hangs loose {} mm above the bed -> join it to the rest or set it down",
            spot(at),
            short(*h)
        ));
    }
    if p.floating.len() > 2 {
        out.push(format!("{} more loose pieces", p.floating.len() - 2));
    }
    if p.overhang > 10.0 {
        let at = p.overhang_at.as_ref().map(spot).unwrap_or_default();
        let fix = if !p.turn.is_empty() && p.turned_overhang < p.overhang * 0.95 - 1.0 {
            format!("{} (then {} mm2)", p.turn, short(p.turned_overhang.round()))
        } else {
            "print with supports or chamfer to 45 degrees".into()
        };
        out.push(format!("overhang {} mm2 over 45 degrees, {at} -> {fix}", short(p.overhang.round())));
    }
    out
}

fn print_lines(p: &Print, o: &Options, out: &mut String) {
    let [w, d, h] = p.size;
    let kind = if o.resin { "resin" } else { "fdm" };
    // a solid without two opposite faces (a pyramid) has no wall to name
    let wall = p.wall.as_ref().map_or(String::new(), |w| format!("; thinnest wall {} mm", short(w.0)));
    let gap = p.gap.as_ref().map_or(String::new(), |g| format!(", joint gap {} mm", short(g.0)));
    let amount = if o.resin {
        format!("{} ml, {} g", short(p.volume), short(p.grams))
    } else {
        format!("{} cm3, about {} g / {} m filament", short(p.volume), short(p.grams), short(p.metres))
    };
    let way = if !p.fits {
        "too big for the bed"
    } else if p.turn.is_empty() {
        "best as it is"
    } else {
        p.turn
    };
    out.push_str(&format!(
        "print   {kind} {} x {} x {} mm, {way}{wall}{gap}; {amount}\n",
        short(w),
        short(d),
        short(h)
    ));
    let problems = print_problems(p, o);
    if !problems.is_empty() {
        out.push_str(&format!("fix     {}\n", problems.join("; ")));
    }
}

fn stand_line(s: &Stand) -> String {
    let mass = if s.mass < 1.0 { format!("{} g", short(s.mass * 1000.0)) } else { format!("{} kg", short(s.mass)) };
    let com = short(s.com_height * 1000.0);
    if s.rocks {
        return format!("stand   rests on a point or a line, it rolls or falls -> give it a flat base ({mass})");
    }
    if s.margin <= 0.0 {
        return format!(
            "stand   falls {}: centre of mass {} mm outside its feet -> widen the base there ({mass})",
            s.towards,
            short(-s.margin * 1000.0)
        );
    }
    let weak = if s.angle < 10.0 { " -> wider feet or weight low" } else { "" };
    format!(
        "stand   tips {} at {} degrees or a {} N push at the top; {mass}, centre of mass {com} mm up{weak}",
        s.towards,
        short(s.angle),
        short(s.push)
    )
}

fn verdict(safety: f64) -> &'static str {
    if safety < 1.0 {
        " -> breaks: make it thicker or stronger"
    } else if safety < 2.0 {
        " -> weak: make it thicker or stronger"
    } else {
        ""
    }
}

/// A real but tiny result must not read as "0".
fn tiny(v: f64) -> String {
    if v > 0.0 && v < 5e-5 { "under 0.0001".into() } else { short(v) }
}

fn stress_lines(s: &Stress, shift: P3, out: &mut String) {
    let safety = if s.safety > 1000.0 { "over 1000".into() } else { short(s.safety) };
    out.push_str(&format!(
        "stress  {} N: max {} MPa in {} at {}, moves {} mm, safety {safety} ({} {} MPa)",
        short(s.newtons),
        tiny(s.max_vm / 1e6),
        s.part,
        place(sub(s.at, shift)),
        tiny(s.deflection * 1000.0),
        s.material,
        short(s.strength / 1e6),
    ));
    match s.infill {
        Some((fill, k)) if k < 0.999 => out.push_str(&format!(
            "; with {} % infill safety about {}{}\n",
            short(fill * 100.0),
            short((s.safety * k).min(1000.0)),
            verdict(s.safety * k)
        )),
        _ => {
            out.push_str(verdict(s.safety));
            out.push('\n');
        }
    }
    if !s.notes.is_empty() {
        out.push_str(&format!("note    {}\n", s.notes.join("; ")));
    }
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 32 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn num(v: f64) -> String {
    if v.is_finite() { format!("{}", (v * 1e6).round() / 1e6) } else { "null".into() }
}

fn triple(p: P3) -> String {
    format!("[{},{},{}]", num(p[0]), num(p[1]), num(p[2]))
}

fn spot_json(s: &Spot) -> String {
    format!("{{\"part\":{},\"at\":{}}}", quote(&s.part), triple(s.at))
}

impl Report {
    fn ok(&self) -> bool {
        self.print.as_ref().is_none_or(|p| print_problems(p, &self.options).is_empty())
            && self.stand.as_ref().is_none_or(|s| !s.rocks && s.margin > 0.0)
            && self
                .stress
                .as_ref()
                .is_none_or(|s| s.safety * s.infill.map_or(1.0, |i| i.1) >= 2.0 || s.class == Class::Soft)
    }

    pub fn text(&self) -> String {
        let mut out = format!("{} {} (estimate)\n", if self.ok() { "ok" } else { "check" }, self.name);
        if let Some(p) = &self.print {
            print_lines(p, &self.options, &mut out);
        }
        if let Some(s) = &self.stand {
            out.push_str(&stand_line(s));
            out.push('\n');
        }
        if let Some(s) = &self.stress {
            stress_lines(s, self.shift, &mut out);
        }
        if let Some(h) = &self.heat {
            out.push_str(&format!("heat    {h}\n"));
        }
        if !self.skipped.is_empty() {
            out.push_str(&format!("more    {}\n", self.skipped.join("; ")));
        }
        out
    }

    pub fn json(&self) -> String {
        let mut parts = vec![
            format!("\"ok\":{}", self.ok()),
            "\"estimate\":true".into(),
            format!("\"name\":{}", quote(&self.name)),
        ];
        if let Some(p) = &self.print {
            let problems: Vec<String> = print_problems(p, &self.options).iter().map(|s| quote(s)).collect();
            let wall = p
                .wall
                .as_ref()
                .map_or("null".into(), |(t, s)| format!("{{\"mm\":{},\"where\":{}}}", num(*t), spot_json(s)));
            let gap = p
                .gap
                .as_ref()
                .map_or("null".into(), |g| format!("{{\"mm\":{},\"where\":{}}}", num(g.0), spot_json(&g.2)));
            parts.push(format!(
                "\"print\":{{\"watertight\":{},\"open_edges\":{},\"wall\":{wall},\"gap\":{gap},\"overhang_mm2\":{},\"floating\":{},\"size_mm\":{},\"fits\":{},\"turn\":{},\"volume_cm3\":{},\"grams\":{},\"filament_m\":{},\"problems\":[{}]}}",
                p.open_edges == 0, p.open_edges, num(p.overhang), p.floating.len(), triple(p.size), p.fits, quote(p.turn),
                num(p.volume), num(p.grams), num(p.metres), problems.join(",")
            ));
        }
        if let Some(s) = &self.stand {
            parts.push(format!(
                "\"stand\":{{\"mass_kg\":{},\"com_height_m\":{},\"margin_m\":{},\"tip_degrees\":{},\"push_n\":{},\"towards\":{}}}",
                num(s.mass), num(s.com_height), num(s.margin), num(s.angle), num(s.push), quote(s.towards)
            ));
        }
        if let Some(s) = &self.stress {
            let notes: Vec<String> = s.notes.iter().map(|n| quote(n)).collect();
            parts.push(format!(
                "\"stress\":{{\"newtons\":{},\"max_mpa\":{},\"part\":{},\"at\":{},\"deflection_mm\":{},\"safety\":{},\"material\":{},\"infill_factor\":{},\"cells\":{},\"residual\":{:e},\"notes\":[{}]}}",
                num(s.newtons), num(s.max_vm / 1e6), quote(&s.part), triple(sub(s.at, self.shift)), num(s.deflection * 1000.0),
                num(s.safety), quote(s.material), s.infill.map_or("null".into(), |i| num(i.1)), s.cells, s.residual,
                notes.join(",")
            ));
        }
        if let Some(h) = &self.heat {
            parts.push(format!("\"heat\":{}", quote(h)));
        }
        format!("{{{}}}\n", parts.join(","))
    }
}
