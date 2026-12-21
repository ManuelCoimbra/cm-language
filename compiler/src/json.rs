//! Reads JSON, for the messages of editors.

use std::iter::Peekable;
use std::str::Chars;

pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

const NOTHING: Json = Json::Null;

impl Json {
    /// A member of an object, or null.
    pub fn get(&self, name: &str) -> &Json {
        match self {
            Json::Object(members) => members.iter().find(|(n, _)| n == name).map_or(&NOTHING, |(_, v)| v),
            _ => &NOTHING,
        }
    }
    pub fn text(&self) -> Option<&str> {
        if let Json::Text(s) = self { Some(s) } else { None }
    }
    pub fn list(&self) -> &[Json] {
        if let Json::List(items) = self { items } else { &[] }
    }
}

/// `None` if the text is not JSON.
pub fn parse(text: &str) -> Option<Json> {
    let mut chars = text.chars().peekable();
    let value = value(&mut chars, 0)?;
    space(&mut chars);
    chars.next().is_none().then_some(value)
}

fn space(c: &mut Peekable<Chars>) {
    while c.next_if(|c| c.is_ascii_whitespace()).is_some() {}
}

/// Goes past `wanted` and the space before it, if it is there.
fn sign(c: &mut Peekable<Chars>, wanted: char) -> bool {
    space(c);
    c.next_if_eq(&wanted).is_some()
}

fn value(c: &mut Peekable<Chars>, depth: usize) -> Option<Json> {
    if depth > 200 {
        return None;
    }
    if sign(c, '"') {
        return string(c).map(Json::Text);
    }
    if sign(c, '[') {
        let mut items = Vec::new();
        if !sign(c, ']') {
            loop {
                items.push(value(c, depth + 1)?);
                if sign(c, ']') {
                    break;
                }
                sign(c, ',').then_some(())?;
            }
        }
        return Some(Json::List(items));
    }
    if sign(c, '{') {
        let mut members = Vec::new();
        if !sign(c, '}') {
            loop {
                sign(c, '"').then_some(())?;
                let name = string(c)?;
                sign(c, ':').then_some(())?;
                members.push((name, value(c, depth + 1)?));
                if sign(c, '}') {
                    break;
                }
                sign(c, ',').then_some(())?;
            }
        }
        return Some(Json::Object(members));
    }
    let mut word = String::new();
    while let Some(x) = c.next_if(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        word.push(x);
    }
    match word.as_str() {
        "null" => Some(Json::Null),
        "true" => Some(Json::Bool(true)),
        "false" => Some(Json::Bool(false)),
        _ => word.parse().ok().map(Json::Number),
    }
}

/// The rest of a string, after its first quote.
fn string(c: &mut Peekable<Chars>) -> Option<String> {
    let mut out = String::new();
    loop {
        match c.next()? {
            '"' => return Some(out),
            '\\' => match c.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'u' => {
                    let mut units = vec![unit(c)?];
                    // A character beyond the first 65,536 is two of these.
                    if (0xD800..0xDC00).contains(&units[0]) && c.next_if_eq(&'\\').is_some() {
                        c.next_if_eq(&'u')?;
                        units.push(unit(c)?);
                    }
                    out.push_str(&String::from_utf16_lossy(&units));
                }
                x => out.push(x),
            },
            x => out.push(x),
        }
    }
}

fn unit(c: &mut Peekable<Chars>) -> Option<u16> {
    let digits: String = (0..4).map_while(|_| c.next()).collect();
    u16::from_str_radix(&digits, 16).ok()
}
