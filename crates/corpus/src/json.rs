//! JSON for the browser: answers cross the WASM boundary as one string, written with
//! serde_json and parsed with `JSON.parse` on the TypeScript side. The result types
//! derive `Serialize`; their floats go through [`num`] so the numbers stay short.
//! (`Json` is the older hand-built tree, still used by the trie views.)

use serde::{Serialize, Serializer};

/// Compact JSON text for an answer.
pub fn to_string<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).expect("answers are plain structs and lists with string keys, which always serialize")
}

/// A float rounded to 6 significant digits; whole numbers are written without a
/// fraction (`2`, not `2.0`), and NaN or infinity as `null`. Use with
/// `#[serde(serialize_with = "json::num")]`.
pub fn num<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    let f = *v;
    if !f.is_finite() {
        s.serialize_none()
    } else if f.fract() == 0.0 && f.abs() < 1e15 {
        // Whole and well inside i64's range, so the cast is exact.
        s.serialize_i64(f as i64)
    } else {
        // Parse the rounded text back to drop the digits past the sixth.
        s.serialize_f64(format!("{f:.5e}").parse().unwrap_or(f))
    }
}

/// [`num`] for an optional float (`None` is `null`).
pub fn opt_num<S: Serializer>(v: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    match v {
        Some(f) => num(f, s),
        None => s.serialize_none(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(&'static str, Json)>),
}

impl Json {
    pub fn str(s: impl Into<String>) -> Json {
        Json::Str(s.into())
    }

    pub fn int(v: impl TryInto<i64>) -> Json {
        v.try_into().map_or(Json::Null, Json::Int)
    }

    /// Numbers are rounded to 6 significant digits; NaN and infinity become null.
    pub fn num(v: f64) -> Json {
        if v.is_finite() {
            Json::Num(v)
        } else {
            Json::Null
        }
    }

    pub fn opt<T>(v: Option<T>, f: impl FnOnce(T) -> Json) -> Json {
        v.map_or(Json::Null, f)
    }

    fn write(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => out.push_str(&i.to_string()),
            Json::Num(f) => write_num(*f, out),
            Json::Str(s) => write_str(s, out),
            Json::Arr(items) => write_seq(out, ['[', ']'], items, |item, out| item.write(out)),
            Json::Obj(fields) => write_seq(out, ['{', '}'], fields, |(k, v), out| {
                write_str(k, out);
                out.push(':');
                v.write(out);
            }),
        }
    }
}

fn write_num(f: f64, out: &mut String) {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        out.push_str(&format!("{}", f as i64));
    } else {
        let s = format!("{:.5e}", f);
        // Parse back to drop trailing noise, then print the shortest form.
        let v: f64 = s.parse().unwrap_or(f);
        out.push_str(&format!("{v}"));
    }
}

/// Comma-separated items between two brackets.
fn write_seq<T>(out: &mut String, [open, close]: [char; 2], items: &[T], mut each: impl FnMut(&T, &mut String)) {
    out.push(open);
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        each(item, out);
    }
    out.push(close);
}

/// Compact JSON text; `json.to_string()` gives the string for `JSON.parse`.
impl std::fmt::Display for Json {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = String::new();
        self.write(&mut out);
        f.write_str(&out)
    }
}

fn write_str(s: &str, out: &mut String) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_valid_json() {
        let j = Json::Obj(vec![
            ("word", Json::str("o'er \"quoted\"\n")),
            ("n", Json::int(3u32)),
            ("rate", Json::num(1.0 / 3.0)),
            ("whole", Json::num(2.0)),
            ("nan", Json::num(f64::NAN)),
            ("list", Json::Arr(vec![Json::Bool(true), Json::Null])),
        ]);
        assert_eq!(
            j.to_string(),
            r#"{"word":"o'er \"quoted\"\n","n":3,"rate":0.333333,"whole":2,"nan":null,"list":[true,null]}"#
        );
    }
}
