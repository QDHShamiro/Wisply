//! A text variable stands for a whole outline: `let body = "curve ..."`, then `ext body 0.1`, `path body`.

use super::*;

impl Interp<'_> {
    /// The words of a profile with outline variables written out: `"body - circle 0.05 at 0 0.3"`.
    pub(super) fn unfold(&self, text: &str, deep: u32, out: &mut Vec<String>) {
        for w in text.split_whitespace() {
            match self.words.get(w).filter(|v| v.starts_with('"') && deep < 8) {
                Some(v) if !PROFILE_WORDS.contains(&w) => self.unfold(v.trim_matches('"'), deep + 1, out),
                _ => out.push(w.to_string()),
            }
        }
    }

    /// `sweep "circle 0.002" path body`: the path runs once along an outline, flat at z = 0.
    pub(super) fn outline_path(&mut self, l: &Line, t: &Tok) -> Res<Option<Vec<V3>>> {
        let mut words = Vec::new();
        self.unfold(t.s.trim_matches('"'), 0, &mut words);
        if !words.first().is_some_and(|w| PROFILE_WORDS.contains(&w.as_str())) {
            return Ok(None);
        }
        let s = self.shape2(l, t)?;
        if s.items.len() > 1 {
            return Err(self.err(
                l,
                t,
                "a path follows one outline, not several",
                "path \"curve 0,0 0.2,0.1 0,0.5 mirror\"",
            ));
        }
        Ok(Some(s.items[0].polygon(64).into_iter().map(|p| v3(p[0], p[1], 0.0)).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(src: &str) -> Parsed {
        super::super::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false)
    }
    fn good(src: &str) -> Scene {
        let p = parse(src);
        assert!(p.diags.is_empty(), "{src}: {:?}", p.diags);
        p.scene
    }

    #[test]
    fn an_outline_has_a_name() {
        let s = good(
            "let body = \"curve 0,0 0.2,0.1 0.1,0.3 0,0.5 mirror\"\npart body\n  ext body 0.1\n  ext \"body - circle 0.04 at 0 0.3\" 0.01 at 0 0 0.1\n  sweep \"circle 0.002\" path body at 0 0 0.05\n",
        );
        assert_eq!(s.parts[0].name, "body");
        let b: Vec<&Prim> = s.parts[0].bodies.iter().map(|b| &b.prim).collect();
        let (Prim::Ext { shape: a, .. }, Prim::Ext { shape: c, .. }) = (b[0], b[1]) else { panic!("{b:?}") };
        assert_eq!((a.items.len(), c.items.len()), (1, 2));
        assert_eq!(a.items[0], c.items[0]);
        let Prim::Sweep { path, closed, .. } = b[2] else { panic!() };
        assert!(*closed && path.len() == a.items[0].polygon(8).len());
        let s = good("part a\n  ext \"poly 0,0 0.1,0 0.05,0.2 mirror\" 0.1\n");
        let Prim::Ext { shape, .. } = &s.parts[0].bodies[0].prim else { panic!() };
        assert_eq!(shape.items[0].polygon(8).len(), 5);
    }

    #[test]
    fn a_wrong_outline_is_told() {
        for (src, want) in [
            ("let b = \"curve 0,0 1,1\"\npart a\n  ext b 0.1\n", "at least 3 points"),
            ("let b = \"rect 1 1 - circle 0.1\"\npart a\n  sweep \"circle 0.01\" path b\n", "one outline"),
            ("let b = \"b b\"\npart a\n  ext b 0.1\n", ""),
        ] {
            let p = parse(src);
            assert!(p.diags.iter().any(|d| d.is_error() && d.to_string().contains(want)), "{src}: {:?}", p.diags);
        }
    }
}
