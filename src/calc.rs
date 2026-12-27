//! Small calculator: + - * / ^, parentheses, percent and sqrt. Accepts comma or point.

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: u32,
}

/// The result, when the text is a complete calculation and not just a number
pub fn eval(text: &str) -> Option<String> {
    let clean: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            ',' => '.',
            '×' => '*',
            '÷' => '/',
            c => c,
        })
        .collect();
    let has_operator = clean.char_indices().any(|(i, c)| "*/^%(+".contains(c) || (c == '-' && i > 0));
    if !clean.is_ascii() || !has_operator || !clean.bytes().any(|c| c.is_ascii_digit()) || clean.len() > 200 {
        return None;
    }
    let mut p = Parser { s: clean.as_bytes(), i: 0, depth: 0 };
    let v = p.sum()?;
    (p.i == p.s.len() && v.is_finite()).then(|| format(v))
}

pub fn format(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-9) {
        return format!("{v:e}").replace('.', ",");
    }
    let s = format!("{v:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.replace('.', ",") }
}

impl Parser<'_> {
    fn eat(&mut self, c: u8) -> bool {
        let yes = self.s.get(self.i) == Some(&c);
        self.i += yes as usize;
        yes
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?.0;
        loop {
            let sign = if self.eat(b'+') { 1.0 } else if self.eat(b'-') { -1.0 } else { return Some(v) };
            let (r, percent) = self.product()?;
            // 200 + 10% = 220, as on a pocket calculator
            v += sign * if percent { v * r } else { r };
        }
    }
    /// The value, and whether it is just a percentage
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut percent) = self.unary()?;
        loop {
            if self.eat(b'*') {
                v *= self.unary()?.0;
            } else if self.eat(b'/') {
                v /= self.unary()?.0;
            } else {
                return Some((v, percent));
            }
            percent = false;
        }
    }
    fn unary(&mut self) -> Option<(f64, bool)> {
        self.depth += 1;
        if self.depth > 60 {
            return None;
        }
        let r = if self.eat(b'-') {
            self.unary().map(|(v, p)| (-v, p))
        } else {
            self.power()
        };
        self.depth -= 1;
        r
    }
    fn power(&mut self) -> Option<(f64, bool)> {
        let base = self.atom()?;
        if self.eat(b'^') {
            return Some((base.powf(self.unary()?.0), false));
        }
        if self.eat(b'%') {
            return Some((base / 100.0, true));
        }
        Some((base, false))
    }
    fn atom(&mut self) -> Option<f64> {
        if self.s[self.i..].starts_with(b"sqrt(") {
            self.i += 4;
            return Some(self.atom()?.sqrt());
        }
        if self.eat(b'(') {
            let v = self.sum()?;
            return self.eat(b')').then_some(v);
        }
        let start = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::eval;
    #[test]
    fn calculates() {
        for (q, r) in [
            ("2+2", "4"), ("2+3*4", "14"), ("(2+3)*4", "20"), ("10/4", "2,5"), ("1,5 * 2", "3"), ("2^10", "1024"),
            ("-3+5", "2"), ("-2^2", "-4"), ("200*15%", "30"), ("200+10%", "220"), ("200-10%", "180"), ("50%", "0,5"),
            ("sqrt(81)", "9"), ("0,1+0,2", "0,3"), ("2--2", "4"), ("2^-1", "0,5"), ("5-5", "0"),
        ] {
            assert_eq!(eval(q).as_deref(), Some(r), "{q}");
        }
    }
    #[test]
    fn leaves_other_text_alone() {
        let deep = "(".repeat(150) + "1";
        for q in ["", "42", "-5", "word", "c++", "1/0", "2+", "(2+3", "relatorio-2024", "a4*2", "1.2.3+1", "2+2 é", "()", "+", &deep] {
            assert_eq!(eval(q), None, "{q}");
        }
    }
}
