//! The calculator inside search: `2*(3+4)`, `sqrt(2)`, `15% of 80`.

pub fn eval(src: &str) -> Option<f64> {
    let s = src.trim().trim_end_matches('=').replace(',', ".").replace('×', "*").replace('÷', "/").replace(" of ", "*").replace(" z ", "*");
    if !s.chars().any(|c| c.is_ascii_digit()) && !s.contains("pi") {
        return None;
    }
    // A bare number is not a calculation.
    if s.parse::<f64>().is_ok() {
        return None;
    }
    let mut p = P { c: s.chars().collect(), i: 0, depth: 0 };
    let v = p.sum()?;
    p.skip_ws();
    (p.i == p.c.len() && v.is_finite()).then_some(v)
}

pub fn show(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.10}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if v != 0.0 && v.is_finite() && (trimmed == "0" || trimmed == "-0") {
        return format!("{v:e}");
    }
    trimmed.to_string()
}

struct P {
    c: Vec<char>,
    i: usize,
    depth: u32,
}

impl P {
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn skip_ws(&mut self) {
        while self.peek().is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: char) -> bool {
        self.skip_ws();
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn sum(&mut self) -> Option<f64> {
        self.depth += 1;
        if self.depth > 64 {
            return None;
        }
        let mut v = self.product()?;
        loop {
            if self.eat('+') {
                v += self.product()?
            } else if self.eat('-') {
                v -= self.product()?
            } else {
                self.depth -= 1;
                return Some(v);
            }
            if !v.is_finite() { return None; }
        }
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        loop {
            if self.eat('*') {
                v *= self.unary()?
            } else if self.eat('/') {
                v /= self.unary()?
            } else if self.peek() == Some('(') {
                v *= self.unary()?
            } else {
                return Some(v);
            }
            if !v.is_finite() { return None; }
        }
    }
    fn unary(&mut self) -> Option<f64> {
        let mut neg = false;
        loop {
            if self.eat('-') {
                neg = !neg;
            } else if !self.eat('+') {
                break;
            }
        }
        let v = self.power()?;
        Some(if neg { -v } else { v })
    }
    fn power(&mut self) -> Option<f64> {
        let mut b = self.atom()?;
        while self.eat('%') {
            b /= 100.0;
        }
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 64 {
                return None;
            }
            b = b.powf(self.unary()?);
            self.depth -= 1;
            if !b.is_finite() { return None; }
        }
        Some(b)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.sum()?;
            return self.eat(')').then_some(v);
        }
        let s = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            if self.peek().is_some_and(|c| c == 'e' || c == 'E') {
                self.i += 1;
                if self.peek().is_some_and(|c| c == '+' || c == '-') {
                    self.i += 1;
                }
                let exp_start = self.i;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.i += 1;
                }
                if self.i == exp_start {
                    return None;
                }
            }
            return self.c[s..self.i].iter().collect::<String>().parse::<f64>().ok().filter(|v| v.is_finite());
        }
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let name: String = self.c[s..self.i].iter().collect();
        match name.as_str() {
            "pi" => return Some(std::f64::consts::PI),
            "e" => return Some(std::f64::consts::E),
            _ => {}
        }
        if !self.eat('(') {
            return None;
        }
        let v = self.sum()?;
        if !self.eat(')') {
            return None;
        }
        Some(match name.as_str() {
            "sqrt" => v.sqrt(),
            "sin" => v.sin(),
            "cos" => v.cos(),
            "tan" => v.tan(),
            "ln" => v.ln(),
            "log" => v.log10(),
            "abs" => v.abs(),
            "round" => v.round(),
            _ => return None,
        }).filter(|r| r.is_finite())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scientific_literals_work_inside_expressions() {
        assert_eq!(eval("1e-11*2"), Some(2e-11));
        assert_eq!(eval("1E+3/2"), Some(500.0));
        assert_eq!(eval(".5e-10*2"), Some(1e-10));
        assert_eq!(eval("1e+2+3"), Some(103.0));
        assert_eq!(eval("(-1e-11)*2"), Some(-2e-11));
        assert_eq!(eval("2*e"), Some(2.0 * std::f64::consts::E));
        assert_eq!(eval("1e-11*e"), Some(1e-11 * std::f64::consts::E));
        assert_eq!(eval("1e-400*2"), Some(0.0));
        for bad in ["1e-11", "1e", "1E+", "1e+-2", "1ee2", "1e2e3", ".e5", "1e2.5", "1e400+1", "1/1e400", "1e308*10"] {
            assert_eq!(eval(bad), None, "{bad}");
        }
    }
    #[test]
    fn tiny_nonzero_values_remain_nonzero() {
        for v in [1e-11, -1e-11, 4.9e-11, -4.9e-11, f64::MIN_POSITIVE, f64::from_bits(1), -f64::from_bits(1)] {
            assert_eq!(show(v).parse::<f64>().unwrap().to_bits(), v.to_bits());
        }
        assert_eq!(show(0.0), "0");
        assert_eq!(show(-0.0), "0");
        assert_eq!(show(1e-10), "0.0000000001");
        assert_eq!(show(-1e-10), "-0.0000000001");
        assert_eq!(eval("1/100000000000").map(show).as_deref(), Some("1e-11"));
        assert_eq!(eval("-1/100000000000").map(show).as_deref(), Some("-1e-11"));
    }

    #[test]
    fn rejects_masked_nonfinite_intermediates() {
        for invalid in ["1/(1/0)", "sqrt(-1)^0", "1/(10^999)", "(0/0)^0", "1^sqrt(-1)", "1/ln(0)", "1/(1e308+1e308)", "1/(1e200*1e200)", "1/(1e200(1e200))", "1/(0^-1)"] {
            assert_eq!(eval(invalid), None, "{invalid}");
        }
        for (input, expected) in [("sqrt(9)^0", 1.0), ("0^0", 1.0), ("2(3+4)", 14.0), ("2^3^2", 512.0), ("2^-3", 0.125), ("15% of 80", 12.0), ("-2^2", -4.0)] {
            assert_eq!(eval(input), Some(expected), "{input}");
        }
    }

    #[test]
    fn works() {
        let ok = |s: &str, v: &str| assert_eq!(eval(s).map(show).as_deref(), Some(v), "{s}");
        ok("2*(3+4)", "14");
        ok("2+3*4-1", "13");
        ok("-2^2", "-4");
        ok("15% of 80", "12");
        ok("1,5 * 2", "3");
        ok("0.1+0.2", "0.3");
        ok("sqrt(2)*10", "14.1421356237");
        ok("2(3)", "6");
        for bad in ["42", "disc", "3+", "1/0", "c++", "2026-", "x64"] {
            assert_eq!(eval(bad), None, "{bad}");
        }
        assert_eq!(eval(&"(".repeat(100_000)), None);
        assert_eq!(eval(&"2^".repeat(100_000)), None);
        ok("2^3^2", "512");
    }
}
