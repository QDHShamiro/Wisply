//! Arithmetic expressions: numbers (with mm/cm/m suffix), variables, + - * / % ^, functions.
//! Trigonometry uses degrees (like every angle in Forge).

pub trait Scope {
    fn get(&self, name: &str) -> Option<f64>;
    fn names(&self) -> Vec<String>;
}

#[derive(Debug, Clone)]
pub struct ExprErr {
    pub pos: usize,
    pub msg: String,
    pub hint: String,
}

pub struct Eval<'a> {
    s: &'a [u8],
    i: usize,
    scope: &'a dyn Scope,
    pub warns: Vec<String>,
}

const FUNCS: &[&str] = &[
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sqrt", "abs", "min", "max", "floor", "ceil", "round", "pow",
    "exp", "ln", "log", "clamp", "lerp", "rad", "deg", "sign", "hypot", "rnd",
];

pub fn eval(src: &str, scope: &dyn Scope) -> Result<(f64, Vec<String>), ExprErr> {
    let mut e = Eval { s: src.as_bytes(), i: 0, scope, warns: Vec::new() };
    e.ws();
    if e.i >= e.s.len() {
        return Err(e.err("empty expression", "write a number, e.g. 0.5"));
    }
    let v = e.expr()?;
    e.ws();
    if e.i < e.s.len() {
        return Err(e.err(
            format!("unexpected '{}' in expression '{}'", e.s[e.i] as char, src),
            "check operators and brackets",
        ));
    }
    if !v.is_finite() {
        return Err(ExprErr {
            pos: 0,
            msg: format!("'{src}' is not a finite number"),
            hint: "check divisions by zero".into(),
        });
    }
    Ok((v, e.warns))
}

/// True if the text looks like an expression start (number, name, bracket, sign).
pub fn looks_numeric(t: &str) -> bool {
    let b = t.as_bytes();
    !b.is_empty() && (b[0].is_ascii_digit() || b[0] == b'.' || b[0] == b'(' || b[0] == b'-' || b[0] == b'+')
}

impl Eval<'_> {
    fn err(&self, msg: impl Into<String>, hint: impl Into<String>) -> ExprErr {
        ExprErr { pos: self.i, msg: msg.into(), hint: hint.into() }
    }
    fn ws(&mut self) {
        while self.i < self.s.len() && (self.s[self.i] == b' ' || self.s[self.i] == b'\t') {
            self.i += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.s.get(self.i).copied()
    }
    fn expr(&mut self) -> Result<f64, ExprErr> {
        let mut v = self.term()?;
        while let Some(c) = self.peek() {
            match c {
                b'+' => {
                    self.i += 1;
                    v += self.term()?;
                }
                b'-' => {
                    self.i += 1;
                    v -= self.term()?;
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn term(&mut self) -> Result<f64, ExprErr> {
        let mut v = self.unary()?;
        while let Some(c) = self.peek() {
            match c {
                b'*' if self.s.get(self.i + 1) == Some(&b'*') => break,
                b'*' => {
                    self.i += 1;
                    v *= self.unary()?;
                }
                b'/' => {
                    self.i += 1;
                    let d = self.unary()?;
                    if d == 0.0 {
                        return Err(self.err("division by zero", "check the divisor"));
                    }
                    v /= d;
                }
                b'%' => {
                    self.i += 1;
                    let d = self.unary()?;
                    v = if d == 0.0 { 0.0 } else { v.rem_euclid(d) };
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn unary(&mut self) -> Result<f64, ExprErr> {
        match self.peek() {
            Some(b'-') => {
                self.i += 1;
                Ok(-self.unary()?)
            }
            Some(b'+') => {
                self.i += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Result<f64, ExprErr> {
        let b = self.atom()?;
        match self.peek() {
            Some(b'^') => {
                self.i += 1;
                Ok(b.powf(self.unary()?))
            }
            Some(b'*') if self.s.get(self.i + 1) == Some(&b'*') => {
                self.i += 2;
                Ok(b.powf(self.unary()?))
            }
            _ => Ok(b),
        }
    }
    fn atom(&mut self) -> Result<f64, ExprErr> {
        let c = match self.peek() {
            Some(c) => c,
            None => return Err(self.err("expression ends too early", "complete the expression")),
        };
        if c == b'(' {
            self.i += 1;
            let v = self.expr()?;
            if self.peek() != Some(b')') {
                return Err(self.err("missing ')'", "close the bracket"));
            }
            self.i += 1;
            return Ok(v);
        }
        if c.is_ascii_digit() || c == b'.' {
            return self.number();
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let st = self.i;
            while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_') {
                self.i += 1;
            }
            let name = std::str::from_utf8(&self.s[st..self.i]).unwrap_or("").to_string();
            if self.peek() == Some(b'(') {
                return self.call(&name, st);
            }
            if name == "pi" {
                return Ok(std::f64::consts::PI);
            }
            if name == "tau" {
                return Ok(std::f64::consts::TAU);
            }
            if let Some(v) = self.scope.get(&name) {
                return Ok(v);
            }
            let names = self.scope.names();
            let hint = match crate::diag::nearest(&name, names.iter().map(|s| s.as_str())) {
                Some(n) => format!("did you mean '{n}'? or add: let {name} = 0.1"),
                None => format!("define it first: let {name} = 0.1"),
            };
            return Err(ExprErr { pos: st, msg: format!("unknown name '{name}'"), hint });
        }
        Err(self.err(format!("unexpected '{}'", c as char), "use numbers, names, + - * / ^ and ( )"))
    }
    fn number(&mut self) -> Result<f64, ExprErr> {
        let st = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
            self.i += 1;
        }
        if self.i < self.s.len() && (self.s[self.i] == b'e' || self.s[self.i] == b'E') {
            let j = self.i + 1;
            let j2 = if j < self.s.len() && (self.s[j] == b'-' || self.s[j] == b'+') { j + 1 } else { j };
            if j2 < self.s.len() && self.s[j2].is_ascii_digit() {
                self.i = j2;
                while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                    self.i += 1;
                }
            }
        }
        let txt = std::str::from_utf8(&self.s[st..self.i]).unwrap_or("");
        let v: f64 = txt.parse().map_err(|_| ExprErr {
            pos: st,
            msg: format!("bad number '{txt}'"),
            hint: "write numbers like 0.25 or 25cm".into(),
        })?;
        // unit suffix
        let rest = &self.s[self.i..];
        let unit_end = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
        if unit_end > 0 {
            let u = std::str::from_utf8(&rest[..unit_end]).unwrap_or("");
            let f = match u {
                "mm" => 0.001,
                "cm" => 0.01,
                "m" => 1.0,
                "deg" => 1.0,
                _ => {
                    return Err(ExprErr {
                        pos: self.i,
                        msg: format!("unknown unit '{u}' after {txt}"),
                        hint: "units: mm, cm, m (default m); put a space between values".into(),
                    });
                }
            };
            self.i += unit_end;
            return Ok(v * f);
        }
        Ok(v)
    }
    fn call(&mut self, name: &str, st: usize) -> Result<f64, ExprErr> {
        self.i += 1; // (
        let arg_start = self.i;
        let mut args = Vec::new();
        if self.peek() != Some(b')') {
            loop {
                args.push(self.expr()?);
                match self.peek() {
                    Some(b',') => self.i += 1,
                    Some(b')') => break,
                    _ => return Err(self.err("expected ',' or ')' in function call", "e.g. max(a, b)")),
                }
            }
        }
        let arg_text = String::from_utf8_lossy(&self.s[arg_start..self.i]).to_string();
        self.i += 1; // )
        let n = args.len();
        let need = |k: usize| -> Result<(), ExprErr> {
            if n == k {
                Ok(())
            } else {
                Err(ExprErr {
                    pos: st,
                    msg: format!("{name}() takes {k} argument(s), got {n}"),
                    hint: format!("e.g. {name}({})", vec!["1"; k].join(", ")),
                })
            }
        };
        let a = |i: usize| args.get(i).copied().unwrap_or(0.0);
        if matches!(name, "sin" | "cos" | "tan") && arg_text.contains("pi") {
            self.warns
                .push(format!("{name}() takes degrees, not radians (found pi): use {name}(180) instead of {name}(pi)"));
        }
        let v = match name {
            "sin" => {
                need(1)?;
                a(0).to_radians().sin()
            }
            "cos" => {
                need(1)?;
                a(0).to_radians().cos()
            }
            "tan" => {
                need(1)?;
                a(0).to_radians().tan()
            }
            "asin" => {
                need(1)?;
                a(0).clamp(-1.0, 1.0).asin().to_degrees()
            }
            "acos" => {
                need(1)?;
                a(0).clamp(-1.0, 1.0).acos().to_degrees()
            }
            "atan" => {
                need(1)?;
                a(0).atan().to_degrees()
            }
            "atan2" => {
                need(2)?;
                a(0).atan2(a(1)).to_degrees()
            }
            "sqrt" => {
                need(1)?;
                a(0).max(0.0).sqrt()
            }
            "abs" => {
                need(1)?;
                a(0).abs()
            }
            "sign" => {
                need(1)?;
                if a(0) < 0.0 { -1.0 } else { 1.0 }
            }
            "min" | "max" => {
                if n == 0 {
                    return Err(ExprErr {
                        pos: st,
                        msg: format!("{name}() needs arguments"),
                        hint: format!("{name}(a, b)"),
                    });
                }
                let it = args.iter().copied();
                if name == "min" { it.fold(f64::MAX, f64::min) } else { it.fold(f64::MIN, f64::max) }
            }
            "floor" => {
                need(1)?;
                a(0).floor()
            }
            "ceil" => {
                need(1)?;
                a(0).ceil()
            }
            "round" => {
                need(1)?;
                a(0).round()
            }
            "pow" => {
                need(2)?;
                a(0).powf(a(1))
            }
            "exp" => {
                need(1)?;
                a(0).exp()
            }
            "ln" | "log" => {
                need(1)?;
                a(0).max(1e-300).ln()
            }
            "clamp" => {
                need(3)?;
                a(0).clamp(a(1).min(a(2)), a(2).max(a(1)))
            }
            "lerp" => {
                need(3)?;
                a(0) + (a(1) - a(0)) * a(2)
            }
            "rad" => {
                need(1)?;
                a(0).to_radians()
            }
            "deg" => {
                need(1)?;
                a(0).to_degrees()
            }
            "hypot" => {
                need(2)?;
                a(0).hypot(a(1))
            }
            "rnd" => {
                // deterministic pseudo random in [0,1) from a seed
                need(1)?;
                let mut x = (a(0) * 1000.0).round() as i64 as u32;
                // `--variants`: every variant gets other numbers (a normal build keeps the old ones)
                let seed = self.scope.get("__seed").unwrap_or(0.0) as u32;
                if seed != 0 {
                    x ^= crate::math::hash32(seed.wrapping_mul(0x9e37_79b9));
                }
                let h = crate::math::hash32(x);
                (h as f64) / 4_294_967_296.0
            }
            _ => {
                let hint = match crate::diag::nearest(name, FUNCS.iter().copied()) {
                    Some(f) => format!("did you mean {f}()?"),
                    None => format!("functions: {}", FUNCS.join(" ")),
                };
                return Err(ExprErr { pos: st, msg: format!("unknown function '{name}'"), hint });
            }
        };
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct S;
    impl Scope for S {
        fn get(&self, n: &str) -> Option<f64> {
            (n == "h").then_some(0.45)
        }
        fn names(&self) -> Vec<String> {
            vec!["h".into()]
        }
    }
    fn ev(s: &str) -> f64 {
        eval(s, &S).unwrap().0
    }
    #[test]
    fn basics() {
        assert!((ev("h/2+0.01") - 0.235).abs() < 1e-12);
        assert!((ev("-0.2") + 0.2).abs() < 1e-12);
        assert!((ev("2^3") - 8.0).abs() < 1e-12);
        assert!((ev("sin(30)") - 0.5).abs() < 1e-12);
        assert!((ev("45cm") - 0.45).abs() < 1e-12);
        assert!((ev("max(1, 2, 3)") - 3.0).abs() < 1e-12);
        assert!((ev("2*pi") - std::f64::consts::TAU).abs() < 1e-12);
        assert!((ev("1e-3") - 0.001).abs() < 1e-12);
    }
    #[test]
    fn errors() {
        let e = eval("hh+1", &S).unwrap_err();
        assert!(e.hint.contains("'h'"), "{}", e.hint);
        assert!(eval("sni(3)", &S).unwrap_err().hint.contains("sin"));
        assert!(eval("(1+2", &S).is_err());
        assert!(!eval("sin(pi)", &S).unwrap().1.is_empty());
    }
}
