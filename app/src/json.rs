// A tiny JSON reader/writer: enough for the settings file, and far smaller than serde.

#[derive(Clone, Debug)]
pub enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn get(&self, k: &str) -> Option<&J> {
        if let J::Obj(v) = self {
            // case-insensitive keys: WPF wrote camelCase
            v.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, j)| j)
        } else {
            None
        }
    }
    pub fn str(&self) -> Option<&str> {
        if let J::Str(s) = self { Some(s) } else { None }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            J::Num(n) => Some(*n),
            J::Str(s) => s.parse().ok(),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        if let J::Bool(b) = self { Some(*b) } else { None }
    }
    pub fn arr(&self) -> &[J] {
        if let J::Arr(a) = self { a } else { &[] }
    }
    pub fn obj(&self) -> &[(String, J)] {
        if let J::Obj(o) = self { o } else { &[] }
    }
    pub fn strings(&self) -> Vec<String> {
        self.arr().iter().filter_map(|j| j.str().map(String::from)).collect()
    }
}

pub fn parse(s: &str) -> Option<J> {
    let b = s.as_bytes();
    let mut i = 0;
    let v = val(b, &mut i)?;
    Some(v)
}

fn ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && (b[*i] as char).is_ascii_whitespace() {
        *i += 1;
    }
}

fn val(b: &[u8], i: &mut usize) -> Option<J> {
    ws(b, i);
    if *i < b.len() && b[*i] == 0xEF {
        *i += 3; // BOM
        ws(b, i);
    }
    let c = *b.get(*i)?;
    match c {
        b'{' => {
            *i += 1;
            let mut o = Vec::new();
            loop {
                ws(b, i);
                if *b.get(*i)? == b'}' {
                    *i += 1;
                    break;
                }
                let k = string(b, i)?;
                ws(b, i);
                if *b.get(*i)? != b':' {
                    return None;
                }
                *i += 1;
                let v = val(b, i)?;
                o.push((k, v));
                ws(b, i);
                match *b.get(*i)? {
                    b',' => *i += 1,
                    b'}' => {
                        *i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(J::Obj(o))
        }
        b'[' => {
            *i += 1;
            let mut a = Vec::new();
            loop {
                ws(b, i);
                if *b.get(*i)? == b']' {
                    *i += 1;
                    break;
                }
                a.push(val(b, i)?);
                ws(b, i);
                match *b.get(*i)? {
                    b',' => *i += 1,
                    b']' => {
                        *i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(J::Arr(a))
        }
        b'"' => Some(J::Str(string(b, i)?)),
        b't' => {
            *i += 4;
            Some(J::Bool(true))
        }
        b'f' => {
            *i += 5;
            Some(J::Bool(false))
        }
        b'n' => {
            *i += 4;
            Some(J::Null)
        }
        _ => {
            let st = *i;
            while *i < b.len() && matches!(b[*i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *i += 1;
            }
            std::str::from_utf8(&b[st..*i]).ok()?.parse().ok().map(J::Num)
        }
    }
}

fn string(b: &[u8], i: &mut usize) -> Option<String> {
    if *b.get(*i)? != b'"' {
        return None;
    }
    *i += 1;
    let mut out: Vec<u8> = Vec::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'"' => break,
            b'\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'u' => {
                        let h = std::str::from_utf8(b.get(*i..*i + 4)?).ok()?;
                        let mut cp = u32::from_str_radix(h, 16).ok()?;
                        *i += 4;
                        if (0xD800..0xDC00).contains(&cp) && b.get(*i) == Some(&b'\\') && b.get(*i + 1) == Some(&b'u') {
                            let h2 = std::str::from_utf8(b.get(*i + 2..*i + 6)?).ok()?;
                            let lo = u32::from_str_radix(h2, 16).ok()?;
                            *i += 6;
                            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                        }
                        let ch = char::from_u32(cp).unwrap_or('?');
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    }
                    o => out.push(o),
                }
            }
            o => out.push(o),
        }
    }
    String::from_utf8(out).ok()
}

pub fn esc(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn str_arr(v: &[String], out: &mut String) {
    out.push('[');
    for (i, s) in v.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        esc(s, out);
    }
    out.push(']');
}
