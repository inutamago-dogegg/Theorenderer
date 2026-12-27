//! HLSL の単一 return 式。外部のコンパイラや任意のコードを実行しない。
pub const INITIAL: &str = "float f(float x) {\n    return x;\n}";
struct Parser<'a> {
    rest: &'a str,
    x: f32,
    syntax_only: bool,
}
impl Parser<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start()
    }
    fn take(&mut self, t: &str) -> bool {
        self.space();
        if let Some(r) = self.rest.strip_prefix(t) {
            self.rest = r;
            true
        } else {
            false
        }
    }
    fn need(&mut self, t: &str) -> Result<(), String> {
        if self.take(t) {
            Ok(())
        } else {
            Err(format!("「{t}」を入れてください"))
        }
    }
    fn name(&mut self) -> String {
        self.space();
        let n = self
            .rest
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        let (name, r) = self.rest.split_at(n);
        self.rest = r;
        name.into()
    }
    fn parse(&mut self) -> Result<f32, String> {
        if self.name() != "float" || self.name() != "f" {
            return Err("float f(float x) で始めてください".into());
        }
        self.need("(")?;
        if self.name() != "float" || self.name() != "x" {
            return Err("入力を float x にしてください".into());
        }
        self.need(")")?;
        self.need("{")?;
        if self.name() != "return" {
            return Err("return の後に式を書いてください。繰り返しは使えません".into());
        }
        let v = self.expr(0, 0)?;
        self.need(";")?;
        self.need("}")?;
        self.space();
        if !self.rest.is_empty() {
            return Err("関数は一つだけにしてください".into());
        }
        Ok(v)
    }
    fn expr(&mut self, min: u8, depth: u8) -> Result<f32, String> {
        if depth >= 24 {
            return Err("かっこを減らし、式を分けてください".into());
        }
        let mut v = if self.take("(") {
            let a = self.expr(0, depth + 1)?;
            self.need(")")?;
            a
        } else if self.take("-") {
            -self.expr(3, depth + 1)?
        } else if self
            .rest
            .starts_with(|c: char| c.is_ascii_digit() || c == '.')
        {
            let n = self
                .rest
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'.')
                .count();
            let a = self.rest[..n]
                .parse::<f32>()
                .map_err(|_| "数の小数点を確かめてください")?;
            self.rest = &self.rest[n..];
            self.rest = self.rest.strip_prefix('f').unwrap_or(self.rest);
            a
        } else {
            let word = self.name();
            match word.as_str() {
                "x" => self.x,
                "sin" | "cos" | "abs" | "saturate" | "frac" => {
                    self.need("(")?;
                    let a = self.expr(0, depth + 1)?;
                    self.need(")")?;
                    match word.as_str() {
                        "sin" => a.sin(),
                        "cos" => a.cos(),
                        "abs" => a.abs(),
                        "frac" => a - a.floor(),
                        _ => a.clamp(0., 1.),
                    }
                }
                _ => {
                    return Err(
                        "数、x、sin、cos、abs、frac、saturate のいずれかを書いてください".into(),
                    );
                }
            }
        };
        loop {
            if !self.syntax_only && !v.is_finite() {
                return Err("数を小さくするか、割る数がゼロにならないようにしてください".into());
            }
            self.space();
            let op = self.rest.as_bytes().first().copied();
            let prec = match op {
                Some(b'+' | b'-') => 1,
                Some(b'*' | b'/') => 2,
                _ => break,
            };
            if prec < min {
                break;
            }
            let operator = self.rest;
            self.rest = &self.rest[1..];
            let r = self.expr(prec + 1, depth + 1)?;
            v = match op {
                Some(b'+') => v + r,
                Some(b'-') => v - r,
                Some(b'*') => v * r,
                _ => v / r,
            };
            if !self.syntax_only && !v.is_finite() {
                self.rest = operator;
                return Err("数を小さくするか、割る数がゼロにならないようにしてください".into());
            }
        }
        Ok(v)
    }
}
pub fn run(src: &str, x: f64) -> Result<f64, String> {
    parse(src, x, false)
}
pub(crate) fn valid_source(src: &str) -> bool {
    parse(src, 0., true).is_ok()
}
fn parse(src: &str, x: f64, syntax_only: bool) -> Result<f64, String> {
    if src.len() > 2048 {
        return Err("1行目からの関数が長すぎます。2048バイト以内に分けてください".into());
    }
    let mut p = Parser {
        rest: src,
        x: x as f32,
        syntax_only,
    };
    p.parse().map(f64::from).map_err(|e| {
        format!(
            "{}行目　{e}",
            1 + src[..src.len() - p.rest.len()].matches('\n').count()
        )
    })
}
#[test]
fn bounded_expression() {
    assert_eq!(
        run("float f(float x){ return saturate(x*2+0.25); }", 0.25),
        Ok(0.75)
    );
    for bad in [
        "return x + ;",
        "while(true){}",
        "return 1/0;",
        "return f(x);",
    ] {
        assert!(
            run(&INITIAL.replace("return x;", bad), 1.)
                .unwrap_err()
                .starts_with("2行目")
        );
    }
    assert!(run(&"(".repeat(3000), 0.).is_err());
    assert!(!valid_source("float f(float x){return x+;}"));
    let reciprocal = "float f(float x){\nreturn 1 /\n x;\n}";
    assert!(valid_source(reciprocal));
    assert_eq!(run(reciprocal, 2.), Ok(0.5));
    assert!(run(reciprocal, 0.).unwrap_err().starts_with("2行目"));
}
