//! Minimal JSON writer for the result records (`--result-out`).

use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    UInt(u64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    /// Key-value pairs, written in the given order.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Pretty-prints with two-space indentation.
    pub fn to_string_pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::UInt(n) => write!(out, "{n}").unwrap(),
            // JSON has no NaN / infinity
            Json::Float(x) if !x.is_finite() => out.push_str("null"),
            // `{:?}` is the shortest representation that round-trips, and
            // always keeps a fractional part or an exponent
            Json::Float(x) => write!(out, "{x:?}").unwrap(),
            Json::Str(s) => write_str(out, s),
            Json::Array(items) if items.is_empty() => out.push_str("[]"),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    out.push_str(if i == 0 { "\n" } else { ",\n" });
                    indent(out, depth + 1);
                    item.write(out, depth + 1);
                }
                out.push('\n');
                indent(out, depth);
                out.push(']');
            }
            Json::Object(fields) if fields.is_empty() => out.push_str("{}"),
            Json::Object(fields) => {
                out.push('{');
                for (i, (key, value)) in fields.iter().enumerate() {
                    out.push_str(if i == 0 { "\n" } else { ",\n" });
                    indent(out, depth + 1);
                    write_str(out, key);
                    out.push_str(": ");
                    value.write(out, depth + 1);
                }
                out.push('\n');
                indent(out, depth);
                out.push('}');
            }
        }
    }
}

fn indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub trait ToJson {
    fn to_json(&self) -> Json;
}

impl ToJson for bool {
    fn to_json(&self) -> Json {
        Json::Bool(*self)
    }
}

impl ToJson for u32 {
    fn to_json(&self) -> Json {
        Json::UInt(*self as u64)
    }
}

impl ToJson for u64 {
    fn to_json(&self) -> Json {
        Json::UInt(*self)
    }
}

impl ToJson for usize {
    fn to_json(&self) -> Json {
        Json::UInt(*self as u64)
    }
}

impl ToJson for f64 {
    fn to_json(&self) -> Json {
        Json::Float(*self)
    }
}

impl ToJson for &str {
    fn to_json(&self) -> Json {
        Json::Str(self.to_string())
    }
}

impl ToJson for String {
    fn to_json(&self) -> Json {
        Json::Str(self.clone())
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn to_json(&self) -> Json {
        self.as_ref().map_or(Json::Null, ToJson::to_json)
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn to_json(&self) -> Json {
        Json::Array(self.iter().map(ToJson::to_json).collect())
    }
}

impl<T: ToJson> ToJson for BTreeMap<String, T> {
    fn to_json(&self) -> Json {
        Json::Object(self.iter().map(|(k, v)| (k.clone(), v.to_json())).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_layout() {
        let v = Json::Object(vec![
            ("n".to_string(), 3usize.to_json()),
            ("x".to_string(), 1826.0f64.to_json()),
            ("none".to_string(), None::<usize>.to_json()),
            ("empty".to_string(), Vec::<u64>::new().to_json()),
            (
                "list".to_string(),
                vec![Json::Bool(true), Json::Object(vec![])].to_json_array(),
            ),
        ]);
        assert_eq!(
            v.to_string_pretty(),
            "{\n  \"n\": 3,\n  \"x\": 1826.0,\n  \"none\": null,\n  \"empty\": [],\n  \"list\": [\n    true,\n    {}\n  ]\n}"
        );
    }

    trait IntoArray {
        fn to_json_array(self) -> Json;
    }
    impl IntoArray for Vec<Json> {
        fn to_json_array(self) -> Json {
            Json::Array(self)
        }
    }

    #[test]
    fn floats() {
        let s = |x: f64| Json::Float(x).to_string_pretty();
        assert_eq!(s(0.2), "0.2");
        assert_eq!(s(-1.0), "-1.0");
        assert_eq!(s(2005.8476249999999), "2005.8476249999999");
        assert_eq!(s(1e-7), "1e-7");
        assert_eq!(s(f64::NAN), "null");
        assert_eq!(s(f64::INFINITY), "null");
    }

    #[test]
    fn string_escapes() {
        let s = Json::Str("a\"b\\c\n\t\u{01}é".to_string()).to_string_pretty();
        assert_eq!(s, "\"a\\\"b\\\\c\\n\\t\\u0001é\"");
    }
}
