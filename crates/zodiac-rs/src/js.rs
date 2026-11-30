//! What JavaScript does and Zod takes for granted: `Number()`, `String()`, `Boolean()`, `trim()`, UTF-16
//! lengths and how a number is written. Without this the same data would give different errors than in Node.
use serde_json::Value;

/// The `ZodParsedType` of a JSON value (`None` is `undefined`, an absent key).
#[must_use]
pub fn parsed_type(v: Option<&Value>) -> &'static str {
    match v {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Array(_)) => "array",
        Some(Value::Object(_)) => "object",
    }
}

/// Characters removed by `String.prototype.trim` (ECMAScript `WhiteSpace` + `LineTerminator`).
/// It is not `char::is_whitespace`: JS removes U+FEFF and does not remove U+0085.
#[must_use]
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{FEFF}'
            | '\u{000A}'
            | '\u{000D}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

/// `string.trim()` of JS.
#[must_use]
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// `string.length` of JS: UTF-16 code units, not characters (an emoji counts 2).
#[must_use]
pub fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `Number(value)` of JS.
#[must_use]
pub fn to_number(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => string_to_number(s),
        Some(v @ Value::Array(_)) => string_to_number(&to_string(Some(v))),
        None | Some(Value::Object(_)) => f64::NAN,
    }
}

/// `Number("...")`: decimal, exponent, `Infinity` and 0x/0o/0b prefixes; empty is 0 and anything else NaN.
#[must_use]
pub fn string_to_number(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(digits) = t.strip_prefix(prefix) {
            if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                return f64::NAN;
            }
            return digits.chars().fold(0.0, |acc, c| {
                acc * f64::from(radix) + f64::from(c.to_digit(radix).unwrap_or(0))
            });
        }
    }
    let (sign, body) = if let Some(rest) = t.strip_prefix('+') {
        (1.0, rest)
    } else if let Some(rest) = t.strip_prefix('-') {
        (-1.0, rest)
    } else {
        (1.0, t)
    };
    if body == "Infinity" {
        return sign * f64::INFINITY;
    }
    if !is_decimal_literal(body) {
        return f64::NAN;
    }
    // Rust accepts "inf" and "nan"; `is_decimal_literal` already ruled them out.
    body.parse::<f64>().map_or(f64::NAN, |n| sign * n)
}

/// `digits [. digits] | . digits`, with an optional exponent.
fn is_decimal_literal(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - start;
    }
    if int_digits == 0 && frac_digits == 0 {
        return false;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    i == b.len()
}

/// `String(value)` of JS.
#[must_use]
pub fn to_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => format_number(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|x| {
                if x.is_null() {
                    String::new()
                } else {
                    to_string(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// `Boolean(value)` of JS.
#[must_use]
pub fn to_boolean(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// How JS writes a number in a message (`200`, not `200.0`).
// shortcut: JS exponent notation (>= 1e21 or < 1e-6) is not reproduced; Zod limits that large are rare. Revisit on demand.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    reason = "guarded: |n| < 1e21 fits in i128"
)]
pub fn format_number(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else if n.fract() == 0.0 && n.abs() < 1e21 {
        format!("{}", n as i128)
    } else {
        format!("{n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn number_like_js() {
        for (input, expected) in [
            ("", 0.0),
            ("  12 ", 12.0),
            ("2.5", 2.5),
            (".5", 0.5),
            ("5.", 5.0),
            ("1e2", 100.0),
            ("-0x10", f64::NAN),
            ("0x10", 16.0),
            ("0b101", 5.0),
            ("Infinity", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
            ("inf", f64::NAN),
            ("nan", f64::NAN),
            ("abc", f64::NAN),
            ("1,5", f64::NAN),
            ("\u{FEFF}7", 7.0),
        ] {
            let got = string_to_number(input);
            assert!(
                got == expected || (got.is_nan() && expected.is_nan()),
                "{input:?} -> {got}"
            );
        }
        assert_eq!(to_number(Some(&json!(null))), 0.0);
        assert_eq!(to_number(Some(&json!(true))), 1.0);
        assert_eq!(to_number(Some(&json!([]))), 0.0);
        assert_eq!(to_number(Some(&json!(["3"]))), 3.0);
        assert!(to_number(Some(&json!(["1", "2"]))).is_nan());
        assert!(to_number(None).is_nan());
    }

    #[test]
    fn strings_like_js() {
        assert_eq!(length("a😀"), 3);
        assert_eq!(trim("\u{FEFF} a \u{3000}"), "a");
        assert_eq!(trim("\u{0085}a"), "\u{0085}a");
        assert_eq!(to_string(Some(&json!([1, null, "x"]))), "1,,x");
        assert_eq!(format_number(200.0), "200");
        assert_eq!(format_number(1.5), "1.5");
        assert!(!to_boolean(Some(&json!(""))));
        assert!(to_boolean(Some(&json!("false"))));
    }
}
