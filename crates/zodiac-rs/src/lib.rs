//! Zod 3 (3.25) validation semantics for JSON values in Rust: the same errors, on the same paths, with the
//! same default messages (`v3/locales/en.js`), so a Rust service answers exactly like the Node one.
//!
//! Every validation function takes the value (`None` is an absent key, the `undefined` of JS) and returns:
//! - `Some(value)` when the result is valid or "dirty" (non-fatal issues were recorded, e.g. a failed `min`);
//! - `None` when the value is invalid ("aborted" in Zod: wrong type, unknown enum value...).
//!
//! As in Zod, an object is aborted when any of its fields is aborted, and a `refine` only runs when what it
//! validates was not aborted. Issues accumulate in a [`Ctx`]; if there is any when validation ends,
//! [`Ctx::finish`] fails with [`Errors`].
//!
//! You rarely call these by hand: `zodiac-rs-codegen` generates the calls from your Zod schemas.
#![warn(missing_docs)]
#![allow(
    clippy::float_cmp,
    reason = "JS compares numbers with exact IEEE equality; that is the semantics being reproduced"
)]

use serde::{Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub mod conformance;
pub mod js;
mod primitives;
pub use primitives::*;

/// One segment of an issue path: an object key or an array index.
#[derive(Debug, Clone, PartialEq)]
pub enum Seg {
    /// An object key.
    Key(String),
    /// An array index.
    Index(usize),
}

/// One validation error: where it happened and what Zod would say.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    /// Location of the offending value; empty for the root value.
    pub path: Vec<Seg>,
    /// The message, identical to the one Zod produces.
    pub message: String,
}

impl Issue {
    /// The path as an API usually writes it: `lines.0.amount`, or `root` for the value itself.
    #[must_use]
    pub fn path_key(&self) -> String {
        if self.path.is_empty() {
            return "root".into();
        }
        self.path
            .iter()
            .map(|s| match s {
                Seg::Key(k) => k.clone(),
                Seg::Index(i) => i.to_string(),
            })
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// The errors of a failed validation, in the order Zod reports them.
#[derive(Debug, Clone, PartialEq)]
pub struct Errors(pub Vec<Issue>);

impl Errors {
    /// Groups messages by path key (`a.0.b`, or `root`), keeping the order of appearance: the usual
    /// `fieldErrors` shape of an API error envelope.
    #[must_use]
    pub fn field_errors(&self) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for issue in &self.0 {
            out.entry(issue.path_key())
                .or_default()
                .push(issue.message.clone());
        }
        out
    }
}

/// Where validation currently is, and the issues found so far.
#[derive(Debug, Default)]
pub struct Ctx {
    issues: Vec<Issue>,
    path: Vec<Seg>,
}

impl Ctx {
    /// An empty context at the root path.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records an issue at the current path.
    pub fn issue(&mut self, message: impl Into<String>) {
        self.issues.push(Issue {
            path: self.path.clone(),
            message: message.into(),
        });
    }

    /// Records an issue at a path relative to the current one: the `path` option of a Zod `refine`.
    pub fn issue_at(&mut self, relative: &[&str], message: impl Into<String>) {
        let mut path = self.path.clone();
        path.extend(relative.iter().map(|k| Seg::Key((*k).to_string())));
        self.issues.push(Issue {
            path,
            message: message.into(),
        });
    }

    /// How many issues there are so far. If it grows during a step, that step ended "dirty".
    #[must_use]
    pub fn count(&self) -> usize {
        self.issues.len()
    }

    /// Runs `f` with `key` appended to the path.
    pub fn key<T>(&mut self, key: &str, f: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(Seg::Key(key.to_string()));
        let out = f(self);
        self.path.pop();
        out
    }

    /// Runs `f` with an array `index` appended to the path.
    pub fn index<T>(&mut self, index: usize, f: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(Seg::Index(index));
        let out = f(self);
        self.path.pop();
        out
    }

    /// A separate context at the same path (each option of a union is tried in its own).
    fn child(&self) -> Self {
        Self {
            issues: Vec::new(),
            path: self.path.clone(),
        }
    }

    /// Ends the validation: valid only if there is a value and no issue at all, like `safeParse`.
    ///
    /// # Errors
    /// Returns every recorded [`Issue`] when there is any, or when the value was aborted.
    pub fn finish<T>(self, out: Option<T>) -> Result<T, Errors> {
        match out {
            Some(value) if self.issues.is_empty() => Ok(value),
            _ => Err(Errors(self.issues)),
        }
    }
}

/// An `.optional().nullable()` field. In Zod "not sent" and "sent as null" are different things
/// (in a PATCH: leave untouched versus clear).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Nullish<T> {
    /// The key was not present.
    #[default]
    Absent,
    /// The key was present and `null`.
    Null,
    /// The key was present with a value.
    Value(T),
}

impl<T> Nullish<T> {
    /// True for [`Nullish::Absent`]. Use it as `skip_serializing_if = "Nullish::is_absent"`.
    #[must_use]
    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }

    /// The value, if there is one.
    #[must_use]
    pub fn as_option(&self) -> Option<&T> {
        match self {
            Self::Value(v) => Some(v),
            _ => None,
        }
    }

    /// Maps the value, leaving `Absent` and `Null` alone.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Nullish<U> {
        match self {
            Self::Absent => Nullish::Absent,
            Self::Null => Nullish::Null,
            Self::Value(v) => Nullish::Value(f(v)),
        }
    }
}

/// Serialized like Zod's output: `Null` is `null`. An `Absent` must be skipped by the containing struct
/// (`skip_serializing_if = "Nullish::is_absent"`); on its own it also writes `null`.
impl<T: Serialize> Serialize for Nullish<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Value(v) => v.serialize(s),
            _ => s.serialize_none(),
        }
    }
}

/// A JS `Date`: serialized with milliseconds and `Z`, like `toISOString()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JsDate(pub chrono::DateTime<chrono::Utc>);

impl Serialize for JsDate {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    }
}

/// What the conformance tests compare with Zod: `{"ok": data}` or `{"fieldErrors": {...}}`.
///
/// It is the same shape `recordCases` (the npm package) records from `safeParse`.
pub fn outcome<T: Serialize>(result: Result<T, Errors>) -> Value {
    let mut m = Map::new();
    match result {
        Ok(data) => {
            m.insert(
                "ok".into(),
                serde_json::to_value(data).unwrap_or(Value::Null),
            );
        }
        Err(errors) => {
            let fields = serde_json::to_value(errors.field_errors()).unwrap_or(Value::Null);
            m.insert("fieldErrors".into(), fields);
        }
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn paths_are_written_like_the_api() {
        let mut ctx = Ctx::new();
        ctx.issue("root problem");
        ctx.key("lines", |ctx| {
            ctx.index(0, |ctx| ctx.key("amount", |ctx| ctx.issue("bad")));
        });
        ctx.key("a", |ctx| ctx.issue_at(&["b", "c"], "relative"));
        let Err(errors) = ctx.finish(Some(())) else {
            panic!("issues were recorded");
        };
        let keys: Vec<_> = errors.0.iter().map(Issue::path_key).collect();
        assert_eq!(keys, ["root", "lines.0.amount", "a.b.c"]);
    }

    #[test]
    fn field_errors_keep_order_per_path() {
        let mut ctx = Ctx::new();
        ctx.key("x", |ctx| ctx.issue("one"));
        ctx.key("y", |ctx| ctx.issue("other"));
        ctx.key("x", |ctx| ctx.issue("two"));
        let errors = ctx.finish(Some(())).unwrap_err();
        let fe = errors.field_errors();
        assert_eq!(fe["x"], ["one", "two"]);
        assert_eq!(fe["y"], ["other"]);
    }

    #[test]
    fn finish_fails_when_aborted_or_dirty() {
        assert_eq!(Ctx::new().finish(Some(1)), Ok(1));
        assert_eq!(Ctx::new().finish::<i32>(None), Err(Errors(vec![])));
        let mut ctx = Ctx::new();
        ctx.issue("dirty");
        assert!(ctx.finish(Some(1)).is_err());
    }

    #[test]
    fn nullish_distinguishes_absent_from_null() {
        let absent: Nullish<i32> = Nullish::default();
        assert!(absent.is_absent());
        assert_eq!(Nullish::<i32>::Null.as_option(), None);
        assert_eq!(Nullish::Value(2).as_option(), Some(&2));
        assert_eq!(Nullish::Value(2).map(|x| x + 1), Nullish::Value(3));
        assert_eq!(Nullish::<i32>::Null.map(|x| x + 1), Nullish::Null);
        assert_eq!(serde_json::to_value(Nullish::Value(2)).unwrap(), json!(2));
        assert_eq!(
            serde_json::to_value(Nullish::<i32>::Null).unwrap(),
            json!(null)
        );
    }

    #[test]
    fn js_date_serializes_like_to_iso_string() {
        let d = chrono::DateTime::UNIX_EPOCH;
        assert_eq!(
            serde_json::to_value(JsDate(d)).unwrap(),
            json!("1970-01-01T00:00:00.000Z")
        );
    }

    #[test]
    fn outcome_shapes() {
        assert_eq!(outcome::<i32>(Ok(5)), json!({"ok": 5}));
        let mut ctx = Ctx::new();
        ctx.key("a", |ctx| ctx.issue("Required"));
        let err = ctx.finish(Some(1)).unwrap_err();
        assert_eq!(
            outcome::<i32>(Err(err)),
            json!({"fieldErrors": {"a": ["Required"]}})
        );
    }
}
