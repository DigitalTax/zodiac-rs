//! What JavaScript does and Zod takes for granted: `Number()`, `String()`, `Boolean()`, `trim()`, UTF-16
//! lengths and how a number is written. Without this the same data would give different errors than in Node.
use serde_json::{Map, Value};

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

/// `Some(i)` when `key` is a canonical array index (`"0"`, `"17"`, up to 4294967294): JS lists those keys first,
/// in ascending order.
#[must_use]
pub fn array_index(key: &str) -> Option<u32> {
    if key.is_empty()
        || (key.len() > 1 && key.starts_with('0'))
        || !key.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    key.parse::<u32>().ok().filter(|i| *i != u32::MAX)
}

/// The text as UTF-16 code units, each unit one `char`: units outside the surrogate range stay themselves and
/// surrogates move to U+F0000..U+F07FF. An astral character becomes two characters, as it is two units in JS,
/// which is what a regex without the `u` flag sees. Text without astral characters is returned unchanged.
#[must_use]
pub fn utf16_units(s: &str) -> std::borrow::Cow<'_, str> {
    if s.chars().all(|c| u32::from(c) <= 0xFFFF) {
        return std::borrow::Cow::Borrowed(s);
    }
    let mapped = s
        .encode_utf16()
        .map(|u| {
            if (0xD800..=0xDFFF).contains(&u) {
                u32::from(u) - 0xD800 + 0xF0000
            } else {
                u32::from(u)
            }
        })
        .filter_map(char::from_u32)
        .collect();
    std::borrow::Cow::Owned(mapped)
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
            return radix_to_f64(digits, radix);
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

/// `String(value)` of JS. Nested arrays are walked iteratively, so no input can overflow the stack.
#[must_use]
pub fn to_string(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => format_number(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(items)) => array_to_string(items),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// `Array.prototype.toString`: `join(",")` where `null` is empty and nested arrays are joined the same way.
fn array_to_string(root: &[Value]) -> String {
    let mut out = String::new();
    let mut stack = vec![(root.iter(), true)];
    while let Some((iter, first)) = stack.last_mut() {
        let Some(item) = iter.next() else {
            stack.pop();
            continue;
        };
        if !*first {
            out.push(',');
        }
        *first = false;
        match item {
            Value::Array(inner) => stack.push((inner.iter(), true)),
            Value::Null => {}
            other => out.push_str(&to_string(Some(other))),
        }
    }
    out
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

/// `Number::toString` of ECMAScript (`String(n)`, also how numbers appear in messages): shortest round-trip
/// digits, the closest one when several have that length, and the exponent forms (`1e+21`, `1e-7`).
#[must_use]
pub fn format_number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let a = n.abs();
    let shortest = format!("{a:e}");
    // Rust picks any shortest candidate; ECMAScript wants the closest to the exact value (ties: even digit).
    let digits_len = shortest
        .split('e')
        .next()
        .map_or(1, |m| m.chars().filter(char::is_ascii_digit).count());
    let closest = format!("{:.*e}", digits_len.saturating_sub(1), a);
    let text = if closest.parse::<f64>() == Ok(a) {
        closest
    } else {
        shortest
    };
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let k = i64::try_from(digits.len()).unwrap_or(i64::MAX);
    let point = exponent.parse::<i64>().unwrap_or(0) + 1; // value = 0.DIGITS * 10^point
    let body = if k <= point && point <= 21 {
        format!(
            "{digits}{}",
            "0".repeat(usize::try_from(point - k).unwrap_or(0))
        )
    } else if 0 < point && point <= 21 {
        let at = usize::try_from(point).unwrap_or(0);
        format!("{}.{}", &digits[..at], &digits[at..])
    } else if -6 < point && point <= 0 {
        format!(
            "0.{}{digits}",
            "0".repeat(usize::try_from(-point).unwrap_or(0))
        )
    } else {
        let e = point - 1;
        let sign = if e < 0 { '-' } else { '+' };
        let first = &digits[..1];
        let rest = &digits[1..];
        let dot = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        format!("{first}{dot}e{sign}{}", e.abs())
    };
    if n < 0.0 { format!("-{body}") } else { body }
}

/// The exact value of a `0x`/`0o`/`0b` digit string (already validated), correctly rounded once, like JS.
fn radix_to_f64(digits: &str, radix: u32) -> f64 {
    let bits_per_digit = match radix {
        16 => 4,
        8 => 3,
        _ => 1,
    };
    let mut bits: Vec<bool> = Vec::with_capacity(digits.len() * bits_per_digit);
    for c in digits.chars() {
        let d = c.to_digit(radix).unwrap_or(0);
        for shift in (0..bits_per_digit).rev() {
            bits.push((d >> shift) & 1 == 1);
        }
    }
    let first = bits.iter().position(|b| *b).unwrap_or(bits.len());
    let bits = &bits[first..];
    let mantissa_bits = bits.len().min(53);
    let mut mantissa = bits[..mantissa_bits]
        .iter()
        .fold(0_u64, |acc, b| (acc << 1) | u64::from(*b));
    let rest = &bits[mantissa_bits..];
    if let Some((guard, sticky)) = rest.split_first() {
        let sticky = sticky.iter().any(|b| *b);
        if *guard && (sticky || mantissa & 1 == 1) {
            mantissa += 1;
        }
    }
    if rest.len() > 1100 {
        return f64::INFINITY;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "mantissa has at most 54 significant bits and is rounded already"
    )]
    let m = mantissa as f64;
    let mut out = m;
    // Scale by 2^rest.len() in steps that stay finite, so a result above f64::MAX becomes Infinity.
    let mut left = rest.len();
    while left > 0 {
        let step = left.min(1000);
        out *= 2f64.powi(i32::try_from(step).unwrap_or(1000));
        left -= step;
    }
    out
}

/// A deep copy of `value` made without recursion (`Value::clone` recurses and overflows the stack on deep input).
#[must_use]
pub fn clone_value(value: &Value) -> Value {
    enum Frame<'a> {
        Array(std::slice::Iter<'a, Value>, Vec<Value>),
        Object(
            serde_json::map::Iter<'a>,
            Map<String, Value>,
            Option<String>,
        ),
    }
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut pending = Some(value);
    let mut done: Option<Value> = None;
    loop {
        if let Some(v) = pending.take() {
            match v {
                Value::Array(a) => stack.push(Frame::Array(a.iter(), Vec::with_capacity(a.len()))),
                Value::Object(m) => stack.push(Frame::Object(m.iter(), Map::new(), None)),
                leaf => done = Some(leaf.clone()),
            }
        }
        if let Some(finished) = done.take() {
            match stack.last_mut() {
                None => return finished,
                Some(Frame::Array(_, out)) => out.push(finished),
                Some(Frame::Object(_, out, key)) => {
                    if let Some(k) = key.take() {
                        out.insert(k, finished);
                    }
                }
            }
        }
        match stack.last_mut() {
            None => return Value::Null,
            Some(Frame::Array(iter, _)) => match iter.next() {
                Some(next) => pending = Some(next),
                None => {
                    if let Some(Frame::Array(_, out)) = stack.pop() {
                        done = Some(Value::Array(out));
                    }
                }
            },
            Some(Frame::Object(iter, _, key)) => match iter.next() {
                Some((k, next)) => {
                    *key = Some(k.clone());
                    pending = Some(next);
                }
                None => {
                    if let Some(Frame::Object(_, out, _)) = stack.pop() {
                        done = Some(Value::Object(out));
                    }
                }
            },
        }
    }
}

/// A raw JSON value (what a `preprocess` hook returns) that is dropped without recursion.
#[derive(Debug)]
pub struct Owned(Option<Value>);

impl Owned {
    /// Takes ownership of the value.
    #[must_use]
    pub fn new(value: Option<Value>) -> Self {
        Self(value)
    }

    /// Borrows the value (`None` is `undefined`).
    #[must_use]
    pub fn as_ref(&self) -> Option<&Value> {
        self.0.as_ref()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        let mut stack: Vec<Value> = self.0.take().into_iter().collect();
        while let Some(v) = stack.pop() {
            match v {
                Value::Array(items) => stack.extend(items),
                Value::Object(map) => stack.extend(map.into_iter().map(|(_, x)| x)),
                _ => {}
            }
        }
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
        // Expected strings come from Node's `String(n)`.
        for (n, expected) in [
            (1e21, "1e+21"),
            (1e-7, "1e-7"),
            (1e-6, "0.000001"),
            (1.2e21, "1.2e+21"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (-1_921_607_225_667_685.2, "-1921607225667685.2"),
            (2f64.powi(58), "288230376151711740"),
            (9_223_372_036_854_775_808.0, "9223372036854776000"),
            (1e20, "100000000000000000000"),
            (0.1 + 0.2, "0.30000000000000004"),
            (-0.0, "0"),
        ] {
            assert_eq!(format_number(n), expected);
        }
        assert_eq!(
            string_to_number("0x20000000000001F"),
            144_115_188_075_855_900.0
        );
        assert_eq!(
            string_to_number("0b111111111111111111111111111111111111111111111111111111111111"),
            1_152_921_504_606_847_000.0
        );
        assert_eq!(
            string_to_number(&format!("0x{}", "f".repeat(260))),
            f64::INFINITY
        );
        assert_eq!(
            string_to_number("0o777777777777777777777777777777"),
            1.237_940_039_285_380_3e27
        );
        assert!(!to_boolean(Some(&json!(""))));
        assert!(to_boolean(Some(&json!("false"))));
    }

    #[test]
    fn deep_values_do_not_overflow_the_stack() {
        let mut v = json!("1");
        for _ in 0..200_000 {
            v = Value::Array(vec![v]);
        }
        assert_eq!(to_string(Some(&v)), "1");
        let copy = Owned::new(Some(clone_value(&v)));
        assert!(copy.as_ref().is_some_and(Value::is_array));
        drop(copy);
        drop(Owned::new(Some(v)));
    }

    #[test]
    fn keys_and_units() {
        assert_eq!(array_index("0"), Some(0));
        assert_eq!(array_index("4294967294"), Some(4_294_967_294));
        for k in ["", "01", "-1", "4294967295", "1.5", "a"] {
            assert_eq!(array_index(k), None, "{k}");
        }
        assert_eq!(utf16_units("ab"), "ab");
        assert_eq!(utf16_units("😀").chars().count(), 2);
    }
}
