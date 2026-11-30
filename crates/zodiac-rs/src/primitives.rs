//! The Zod 3 types one by one, with their checks in the same order and the messages of `locales/en.js`.
use crate::{Ctx, js};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// Zod's `util.joinValues`: `'a' | 'b'`.
fn join_values(values: &[&str], separator: &str) -> String {
    values
        .iter()
        .map(|v| format!("'{v}'"))
        .collect::<Vec<_>>()
        .join(separator)
}

fn invalid_type(ctx: &mut Ctx, expected: &str, v: Option<&Value>) {
    let received = js::parsed_type(v);
    if received == "undefined" {
        ctx.issue("Required");
    } else {
        ctx.issue(format!("Expected {expected}, received {received}"));
    }
}

fn message(custom: Option<&str>, default: impl FnOnce() -> String) -> String {
    custom.map_or_else(default, str::to_string)
}

// ----------------------------------------------------------------------------------------------------------------
// string

/// A check of `z.string()`, applied in order (transforms like `Trim` affect the checks after them).
/// The `Option<&str>` of each variant is the custom message, if any.
#[derive(Debug)]
#[non_exhaustive]
pub enum StrCheck {
    /// `.min(n)`, in UTF-16 units.
    Min(usize, Option<&'static str>),
    /// `.max(n)`, in UTF-16 units.
    Max(usize, Option<&'static str>),
    /// `.length(n)`, in UTF-16 units.
    Length(usize, Option<&'static str>),
    /// `.email()`.
    Email(Option<&'static str>),
    /// `.uuid()`.
    Uuid(Option<&'static str>),
    /// `.regex(re)` on a pattern translated for code points (a JS regex with the `u` flag).
    Regex(&'static LazyLock<Regex>, Option<&'static str>),
    /// `.regex(re)` on a pattern translated for UTF-16 code units (a JS regex without the `u` flag): the
    /// text is matched with each surrogate mapped to its own character, see [`js::utf16_units`].
    RegexUtf16(&'static LazyLock<Regex>, Option<&'static str>),
    /// `.datetime({ offset, local, precision })`.
    Datetime {
        /// Accept `+HH:MM` offsets as well as `Z`.
        offset: bool,
        /// Accept a missing `Z`.
        local: bool,
        /// Exact fractional-second digits (`Some(0)`: none).
        precision: Option<u32>,
        /// Custom message.
        message: Option<&'static str>,
    },
    /// `.startsWith(prefix)`.
    StartsWith(&'static str, Option<&'static str>),
    /// `.endsWith(suffix)`.
    EndsWith(&'static str, Option<&'static str>),
    /// `.trim()` (a transform).
    Trim,
    /// `.toLowerCase()` (a transform).
    ToLowerCase,
    /// `.toUpperCase()` (a transform).
    ToUpperCase,
}

// Zod 3.25 (`types.js`) without the look-aheads, which the regex crate lacks; they are done by hand in `is_email`.
#[allow(
    clippy::expect_used,
    reason = "literal pattern; the `patterns_compile` test builds it"
)]
static EMAIL_BODY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([A-Za-z0-9_'+\-\.]*)[A-Za-z0-9_+-]@([A-Za-z0-9][A-Za-z0-9\-]*\.)+[A-Za-z]{2,}$")
        .expect("literal email pattern")
});
#[allow(
    clippy::expect_used,
    reason = "literal pattern; the `patterns_compile` test builds it"
)]
static UUID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")
        .expect("literal uuid pattern")
});

/// Zod's `/^(?!\.)(?!.*\.\.)…/i`. Its `/i` without `u` only folds ASCII case.
fn is_email(s: &str) -> bool {
    !s.starts_with('.') && !s.contains("..") && EMAIL_BODY.is_match(s)
}

/// Zod 3.25's `datetimeRegex`, leap years included. `None` only if `precision` is so large the regex cannot be built.
fn build_datetime_regex(offset: bool, local: bool, precision: Option<u32>) -> Option<Regex> {
    let date = r"((\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-((0[13578]|1[02])-(0[1-9]|[12]\d|3[01])|(0[469]|11)-(0[1-9]|[12]\d|30)|(02)-(0[1-9]|1\d|2[0-8])))";
    let seconds = match precision {
        Some(0) => r"[0-5]\d".to_string(),
        Some(p) => format!(r"[0-5]\d\.\d{{{p}}}"),
        None => r"[0-5]\d(\.\d+)?".to_string(),
    };
    let quantifier = if precision.is_some_and(|p| p > 0) {
        "+"
    } else {
        "?"
    };
    let time = format!(r"([01]\d|2[0-3]):[0-5]\d(:{seconds}){quantifier}");
    let mut opts = vec![if local { "Z?" } else { "Z" }.to_string()];
    if offset {
        opts.push(r"([+-]\d{2}:?\d{2})".to_string());
    }
    // (?-u): \d is 0-9 only, as in JS.
    Regex::new(&format!(r"(?-u)^{date}T{time}({})$", opts.join("|"))).ok()
}

type DatetimeKey = (bool, bool, Option<u32>);

/// The datetime regex for these options, built once per combination and shared.
fn datetime_regex(offset: bool, local: bool, precision: Option<u32>) -> Option<Arc<Regex>> {
    static CACHE: LazyLock<Mutex<HashMap<DatetimeKey, Option<Arc<Regex>>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache
        .entry((offset, local, precision))
        .or_insert_with(|| build_datetime_regex(offset, local, precision).map(Arc::new))
        .clone()
}

/// `z.string()` with its checks. `coerce` is `z.coerce.string()` (JS `String(value)`).
/// Returns the value after the transforming checks (`trim`, case), or `None` if it is not a string.
pub fn string(
    ctx: &mut Ctx,
    v: Option<&Value>,
    coerce: bool,
    checks: &[StrCheck],
) -> Option<String> {
    let coerced;
    let v = if coerce {
        coerced = Value::String(js::to_string(v));
        Some(&coerced)
    } else {
        v
    };
    let Some(Value::String(s)) = v else {
        invalid_type(ctx, "string", v);
        return None;
    };
    let mut s = s.clone();
    for check in checks {
        let len = js::length(&s);
        match check {
            StrCheck::Min(n, m) if len < *n => {
                ctx.issue(message(*m, || {
                    format!("String must contain at least {n} character(s)")
                }));
            }
            StrCheck::Max(n, m) if len > *n => {
                ctx.issue(message(*m, || {
                    format!("String must contain at most {n} character(s)")
                }));
            }
            StrCheck::Length(n, m) if len != *n => {
                ctx.issue(message(*m, || {
                    format!("String must contain exactly {n} character(s)")
                }));
            }
            StrCheck::Email(m) if !is_email(&s) => {
                ctx.issue(message(*m, || "Invalid email".into()));
            }
            StrCheck::Uuid(m) if !UUID.is_match(&s) => {
                ctx.issue(message(*m, || "Invalid uuid".into()));
            }
            StrCheck::Regex(re, m) if !re.is_match(&s) => {
                ctx.issue(message(*m, || "Invalid".into()));
            }
            StrCheck::RegexUtf16(re, m) if !re.is_match(&js::utf16_units(&s)) => {
                ctx.issue(message(*m, || "Invalid".into()));
            }
            StrCheck::Datetime {
                offset,
                local,
                precision,
                message: m,
            } if !datetime_regex(*offset, *local, *precision).is_some_and(|re| re.is_match(&s)) => {
                ctx.issue(message(*m, || "Invalid datetime".into()));
            }
            StrCheck::StartsWith(p, m) if !s.starts_with(p) => {
                ctx.issue(message(*m, || {
                    format!("Invalid input: must start with \"{p}\"")
                }));
            }
            StrCheck::EndsWith(p, m) if !s.ends_with(p) => {
                ctx.issue(message(*m, || {
                    format!("Invalid input: must end with \"{p}\"")
                }));
            }
            StrCheck::Trim => s = js::trim(&s).to_string(),
            StrCheck::ToLowerCase => s = s.to_lowercase(),
            StrCheck::ToUpperCase => s = s.to_uppercase(),
            _ => {}
        }
    }
    Some(s)
}

// ----------------------------------------------------------------------------------------------------------------
// number

/// A check of `z.number()`. The `Option<&str>` of each variant is the custom message, if any.
#[derive(Debug)]
#[non_exhaustive]
pub enum NumCheck {
    /// `.int()`.
    Int(Option<&'static str>),
    /// `.min(n)` (inclusive) or `.gt(n)` (not inclusive).
    Min {
        /// The bound.
        value: f64,
        /// `true` for `min`/`gte`, `false` for `gt`.
        inclusive: bool,
        /// Custom message.
        message: Option<&'static str>,
    },
    /// `.max(n)` (inclusive) or `.lt(n)` (not inclusive).
    Max {
        /// The bound.
        value: f64,
        /// `true` for `max`/`lte`, `false` for `lt`.
        inclusive: bool,
        /// Custom message.
        message: Option<&'static str>,
    },
    /// `.finite()`.
    Finite(Option<&'static str>),
}

/// `z.number()` with its checks. `coerce` is `z.coerce.number()` (JS `Number(value)`). NaN aborts.
pub fn number(ctx: &mut Ctx, v: Option<&Value>, coerce: bool, checks: &[NumCheck]) -> Option<f64> {
    let n = if coerce {
        js::to_number(v)
    } else if let Some(Value::Number(n)) = v {
        n.as_f64().unwrap_or(f64::NAN)
    } else {
        invalid_type(ctx, "number", v);
        return None;
    };
    if n.is_nan() {
        ctx.issue("Expected number, received nan");
        return None;
    }
    for check in checks {
        match check {
            NumCheck::Int(m) if !(n.is_finite() && n == n.trunc()) => {
                ctx.issue(message(*m, || "Expected integer, received float".into()));
            }
            NumCheck::Min {
                value,
                inclusive,
                message: m,
            } if (*inclusive && n < *value) || (!inclusive && n <= *value) => {
                let rel = if *inclusive {
                    "greater than or equal to "
                } else {
                    "greater than "
                };
                ctx.issue(message(*m, || {
                    format!("Number must be {rel}{}", js::format_number(*value))
                }));
            }
            NumCheck::Max {
                value,
                inclusive,
                message: m,
            } if (*inclusive && n > *value) || (!inclusive && n >= *value) => {
                let rel = if *inclusive {
                    "less than or equal to"
                } else {
                    "less than"
                };
                ctx.issue(message(*m, || {
                    format!("Number must be {rel} {}", js::format_number(*value))
                }));
            }
            NumCheck::Finite(m) if !n.is_finite() => {
                ctx.issue(message(*m, || "Number must be finite".into()));
            }
            _ => {}
        }
    }
    Some(n)
}

/// `z.number().int()`: like [`number`] but returns an `i64`. If it ended dirty with decimals, the issue is already recorded.
#[allow(
    clippy::cast_possible_truncation,
    reason = "JS numbers are exact only up to 2^53; the cast saturates"
)]
pub fn int(ctx: &mut Ctx, v: Option<&Value>, coerce: bool, checks: &[NumCheck]) -> Option<i64> {
    // shortcut: integers above 2^53 lose precision, as in JS; saturating cast beyond i64.
    number(ctx, v, coerce, checks).map(|n| n as i64)
}

// ----------------------------------------------------------------------------------------------------------------
// boolean, enum, literal

/// `z.boolean()`. `coerce` is `z.coerce.boolean()` (JS `Boolean(value)`, so `"false"` is `true`).
pub fn boolean(ctx: &mut Ctx, v: Option<&Value>, coerce: bool) -> Option<bool> {
    if coerce {
        return Some(js::to_boolean(v));
    }
    if let Some(Value::Bool(b)) = v {
        Some(*b)
    } else {
        invalid_type(ctx, "boolean", v);
        None
    }
}

/// `z.enum([...])`: returns the position of the value in the list.
pub fn enumeration(ctx: &mut Ctx, v: Option<&Value>, values: &[&str]) -> Option<usize> {
    let Some(Value::String(s)) = v else {
        invalid_type(ctx, &join_values(values, " | "), v);
        return None;
    };
    let found = values.iter().position(|x| x == s);
    if found.is_none() {
        ctx.issue(format!(
            "Invalid enum value. Expected {}, received '{s}'",
            join_values(values, " | ")
        ));
    }
    found
}

/// `z.literal(value)`.
pub fn literal(ctx: &mut Ctx, v: Option<&Value>, expected: &Value) -> Option<()> {
    if v == Some(expected) {
        return Some(());
    }
    ctx.issue(format!("Invalid literal value, expected {expected}"));
    None
}

/// One option of a union: validates `v` in `ctx`.
pub type Parser<'a, T> = &'a dyn Fn(&mut Ctx, Option<&Value>) -> Option<T>;

/// `z.union([...])`: the first valid option; if none, the first "dirty" one with its issues;
/// if none, a single "Invalid input".
pub fn union<T>(ctx: &mut Ctx, v: Option<&Value>, options: &[Parser<'_, T>]) -> Option<T> {
    let mut dirty: Option<(T, Ctx)> = None;
    for option in options {
        let mut child = ctx.child();
        let out = option(&mut child, v);
        match out {
            Some(value) if child.count() == 0 => return Some(value),
            Some(value) if dirty.is_none() => dirty = Some((value, child)),
            _ => {}
        }
    }
    if let Some((value, child)) = dirty {
        ctx.issues.extend(child.issues);
        return Some(value);
    }
    ctx.issue("Invalid input");
    None
}

// ----------------------------------------------------------------------------------------------------------------
// object, array

/// Checks that it is an object; the generated code validates the fields with [`Ctx::key`].
pub fn object<'a>(ctx: &mut Ctx, v: Option<&'a Value>) -> Option<&'a Map<String, Value>> {
    if let Some(Value::Object(m)) = v {
        Some(m)
    } else {
        invalid_type(ctx, "object", v);
        None
    }
}

/// `.strict()`: unknown keys are a non-fatal issue on the object itself. They are listed in JS own-property
/// order: integer-like keys ascending first, then the rest in insertion order.
pub fn strict(ctx: &mut Ctx, m: &Map<String, Value>, known: &[&str]) {
    let mut integers: Vec<(u32, &str)> = Vec::new();
    let mut others: Vec<&str> = Vec::new();
    for k in m.keys().map(String::as_str).filter(|k| !known.contains(k)) {
        match js::array_index(k) {
            Some(i) => integers.push((i, k)),
            None => others.push(k),
        }
    }
    integers.sort_unstable();
    let extra: Vec<&str> = integers.into_iter().map(|(_, k)| k).chain(others).collect();
    if !extra.is_empty() {
        ctx.issue(format!(
            "Unrecognized key(s) in object: {}",
            join_values(&extra, ", ")
        ));
    }
}

/// Length checks of `z.array()`: `(bound, custom message)`. The bound is a number as in Zod (it may be
/// negative or fractional).
#[derive(Debug, Default)]
pub struct ArrayChecks {
    /// `.min(n)`.
    pub min: Option<(f64, Option<&'static str>)>,
    /// `.max(n)`.
    pub max: Option<(f64, Option<&'static str>)>,
    /// `.length(n)`.
    pub exact: Option<(f64, Option<&'static str>)>,
}

/// `z.array(item)` with its length checks. Every element is validated (to report all issues);
/// the array is aborted if any element was.
pub fn array<T>(
    ctx: &mut Ctx,
    v: Option<&Value>,
    checks: &ArrayChecks,
    item: impl Fn(&mut Ctx, Option<&Value>) -> Option<T>,
) -> Option<Vec<T>> {
    let Some(Value::Array(items)) = v else {
        invalid_type(ctx, "array", v);
        return None;
    };
    #[allow(clippy::cast_precision_loss, reason = "a length never reaches 2^53")]
    let n = items.len() as f64;
    if let Some((exact, m)) = checks.exact.filter(|(exact, _)| n != *exact) {
        ctx.issue(message(m, || {
            format!(
                "Array must contain exactly {} element(s)",
                js::format_number(exact)
            )
        }));
    }
    if let Some((min, m)) = checks.min.filter(|(min, _)| n < *min) {
        ctx.issue(message(m, || {
            format!(
                "Array must contain at least {} element(s)",
                js::format_number(min)
            )
        }));
    }
    if let Some((max, m)) = checks.max.filter(|(max, _)| n > *max) {
        ctx.issue(message(m, || {
            format!(
                "Array must contain at most {} element(s)",
                js::format_number(max)
            )
        }));
    }
    let parsed: Vec<Option<T>> = items
        .iter()
        .enumerate()
        .map(|(i, x)| ctx.index(i, |ctx| item(ctx, Some(x))))
        .collect();
    parsed.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run<T>(f: impl FnOnce(&mut Ctx) -> Option<T>) -> (Option<T>, Vec<String>) {
        let mut ctx = Ctx::new();
        let out = f(&mut ctx);
        let msgs = match ctx.finish(Some(())) {
            Ok(()) => vec![],
            Err(e) => e.0.into_iter().map(|i| i.message).collect(),
        };
        (out, msgs)
    }

    #[test]
    fn email_like_zod() {
        for ok in ["a@digitaltax.es", "a.b+c@sub.dominio.com", "o'neil@x.io"] {
            assert!(is_email(ok), "{ok}");
        }
        for bad in [
            ".a@x.es",
            "a..b@x.es",
            "a.@x.es",
            "a@x",
            "a@x.e",
            "ſ@x.es",
            "a@-x.es",
        ] {
            assert!(!is_email(bad), "{bad}");
        }
    }

    #[test]
    fn patterns_compile() {
        assert!(EMAIL_BODY.is_match("a@b.co"));
        assert!(UUID.is_match("00000000-0000-0000-0000-000000000000"));
    }

    #[test]
    fn datetime_like_zod() {
        let re = datetime_regex(true, false, None).unwrap();
        for ok in [
            "2026-01-01T00:00:00Z",
            "2024-02-29T10:00:00.123+01:00",
            "2026-01-01T00:00Z",
            "2026-01-01T00:00:00+0100",
        ] {
            assert!(re.is_match(ok), "{ok}");
        }
        for bad in [
            "2025-02-29T00:00:00Z",
            "2026-01-01",
            "2026-01-01T00:00:00",
            "2026-13-01T00:00:00Z",
        ] {
            assert!(!re.is_match(bad), "{bad}");
        }
    }

    #[test]
    fn checks_collect_and_transform_in_order() {
        let (out, msgs) = run(|ctx| {
            string(
                ctx,
                Some(&json!("  ")),
                false,
                &[StrCheck::Trim, StrCheck::Min(1, None)],
            )
        });
        assert_eq!(out.as_deref(), Some(""));
        assert_eq!(msgs, ["String must contain at least 1 character(s)"]);
        let (out, msgs) = run(|ctx| {
            number(
                ctx,
                Some(&json!("Infinity")),
                true,
                &[
                    NumCheck::Int(None),
                    NumCheck::Max {
                        value: 200.0,
                        inclusive: true,
                        message: None,
                    },
                ],
            )
        });
        assert!(out.is_some());
        assert_eq!(
            msgs,
            [
                "Expected integer, received float",
                "Number must be less than or equal to 200"
            ]
        );
    }

    #[test]
    fn union_of_literals_says_invalid_input() {
        let t = json!("true");
        let f = json!("false");
        let a = |ctx: &mut Ctx, v: Option<&Value>| literal(ctx, v, &t).map(|()| true);
        let b = |ctx: &mut Ctx, v: Option<&Value>| literal(ctx, v, &f).map(|()| false);
        let (out, msgs) = run(|ctx| union(ctx, Some(&json!("yes")), &[&a, &b]));
        assert_eq!(out, None);
        assert_eq!(msgs, ["Invalid input"]);
        let (out, _) = run(|ctx| union(ctx, Some(&json!("false")), &[&a, &b]));
        assert_eq!(out, Some(false));
    }

    #[test]
    fn enum_messages() {
        let (_, msgs) = run(|ctx| enumeration(ctx, Some(&json!(3)), &["a", "b"]));
        assert_eq!(msgs, ["Expected 'a' | 'b', received number"]);
        let (_, msgs) = run(|ctx| enumeration(ctx, None, &["a"]));
        assert_eq!(msgs, ["Required"]);
    }
}
