


#[derive(Debug, Clone, PartialEq)]
pub enum Json { Null, Bool(bool), Num(f64), Str(String), Arr(Vec<Json>), Obj(Vec<(String, Json)>) }

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self { Json::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v), _ => None }
    }
    pub fn as_str(&self) -> Option<&str> { match self { Json::Str(s) => Some(s), _ => None } }
    pub fn as_f64(&self) -> Option<f64> { match self { Json::Num(n) => Some(*n), _ => None } }
    pub fn as_arr(&self) -> Option<&[Json]> { match self { Json::Arr(a) => Some(a), _ => None } }
}

pub fn parse(text: &str) -> Result<Json, String> {
    let b: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let v = value(&b, &mut i)?;
    Ok(v)
}

fn ws(b: &[char], i: &mut usize) { while *i < b.len() && matches!(b[*i], ' ' | '\t' | '\n' | '\r') { *i += 1; } }

fn value(b: &[char], i: &mut usize) -> Result<Json, String> {
    ws(b, i);
    if *i >= b.len() { return Err("unexpected end".into()); }
    match b[*i] {
        '{' => {
            *i += 1; let mut m = Vec::new(); ws(b, i);
            if *i < b.len() && b[*i] == '}' { *i += 1; return Ok(Json::Obj(m)); }
            loop {
                ws(b, i); let k = string(b, i)?; ws(b, i);
                if *i >= b.len() || b[*i] != ':' { return Err("expected ':'".into()); }
                *i += 1; let v = value(b, i)?; m.push((k, v)); ws(b, i);
                if *i < b.len() && b[*i] == ',' { *i += 1; continue; }
                if *i < b.len() && b[*i] == '}' { *i += 1; break; }
                return Err("expected ',' or '}'".into());
            }
            Ok(Json::Obj(m))
        }
        '[' => {
            *i += 1; let mut a = Vec::new(); ws(b, i);
            if *i < b.len() && b[*i] == ']' { *i += 1; return Ok(Json::Arr(a)); }
            loop {
                a.push(value(b, i)?); ws(b, i);
                if *i < b.len() && b[*i] == ',' { *i += 1; continue; }
                if *i < b.len() && b[*i] == ']' { *i += 1; break; }
                return Err("expected ',' or ']'".into());
            }
            Ok(Json::Arr(a))
        }
        '"' => Ok(Json::Str(string(b, i)?)),
        't' => { take(b, i, "true")?; Ok(Json::Bool(true)) }
        'f' => { take(b, i, "false")?; Ok(Json::Bool(false)) }
        'n' => { take(b, i, "null")?; Ok(Json::Null) }
        _ => number(b, i),
    }
}

fn take(b: &[char], i: &mut usize, lit: &str) -> Result<(), String> {
    for c in lit.chars() {
        if *i >= b.len() || b[*i] != c { return Err(format!("expected {lit}")); }
        *i += 1;
    }
    Ok(())
}

fn number(b: &[char], i: &mut usize) -> Result<Json, String> {
    let start = *i;
    while *i < b.len() && matches!(b[*i], '-' | '+' | '.' | 'e' | 'E' | '0'..='9') { *i += 1; }
    let s: String = b[start..*i].iter().collect();
    s.parse::<f64>().map(Json::Num).map_err(|_| format!("bad number {s:?}"))
}

fn string(b: &[char], i: &mut usize) -> Result<String, String> {
    if *i >= b.len() || b[*i] != '"' { return Err("expected string".into()); }
    *i += 1;
    let mut out = String::new();
    while *i < b.len() {
        let c = b[*i]; *i += 1;
        match c {
            '"' => return Ok(out),
            '\\' => {
                if *i >= b.len() { return Err("bad escape".into()); }
                let e = b[*i]; *i += 1;
                match e {
                    '"' => out.push('"'), '\\' => out.push('\\'), '/' => out.push('/'),
                    'b' => out.push('\u{8}'), 'f' => out.push('\u{c}'), 'n' => out.push('\n'),
                    'r' => out.push('\r'), 't' => out.push('\t'),
                    'u' => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            if *i >= b.len() { return Err("bad \\u".into()); }
                            let d = b[*i].to_digit(16).ok_or("bad \\u digit")?;
                            code = code * 16 + d; *i += 1;
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    other => return Err(format!("bad escape \\{other}")),
                }
            }
            c => out.push(c),
        }
    }
    Err("unterminated string".into())
}
