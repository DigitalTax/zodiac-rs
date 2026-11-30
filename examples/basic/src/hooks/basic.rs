//! The hooks of `schemas/index.ts`. If a schema changes there, change it here: the conformance test notices.
// Hook names contain `__` (schema__path__kind_n), and their signatures are fixed by the generated code.
#![allow(non_snake_case, clippy::needless_pass_by_value)]
use crate::generated::basic::{DateRange, ListUsersQueryIncludeArchived};
use serde_json::Value;
use zodiac_rs::{Ctx, JsDate};

/// `z.preprocess(v => typeof v === "string" ? v.trim() : v, ...)`.
pub fn create_user__nickname__preprocess_0(value: Option<Value>, _ctx: &mut Ctx) -> Option<Value> {
    match value {
        Some(Value::String(s)) => Some(Value::String(zodiac_rs::js::trim(&s).to_string())),
        other => other,
    }
}

/// `.transform(value => value === "true")`.
pub fn list_users_query__include_archived__transform_0(
    value: ListUsersQueryIncludeArchived,
    _ctx: &mut Ctx,
) -> bool {
    value == ListUsersQueryIncludeArchived::True
}

/// `.transform(value => new Date(value))` on a string already validated as an ISO datetime with offset.
pub fn list_users_query__updated_since__transform_0(value: String, ctx: &mut Ctx) -> JsDate {
    let normalized = value
        .strip_suffix('Z')
        .map_or_else(|| value.clone(), |v| format!("{v}+00:00"));
    let parsed = [
        "%Y-%m-%dT%H:%M:%S%.f%:z",
        "%Y-%m-%dT%H:%M:%S%.f%z",
        "%Y-%m-%dT%H:%M%:z",
        "%Y-%m-%dT%H:%M%z",
    ]
    .iter()
    .find_map(|f| chrono::DateTime::parse_from_str(&normalized, f).ok());
    if let Some(d) = parsed {
        JsDate(d.with_timezone(&chrono::Utc))
    } else {
        // shortcut: Node would yield an `Invalid Date`; Zod's datetime regex already rules these texts out.
        ctx.issue("Invalid date");
        JsDate(chrono::DateTime::UNIX_EPOCH)
    }
}

/// `.refine(value => value.from <= value.to, { message: "to must not be before from", path: ["to"] })`.
pub fn date_range__refine_0(value: &DateRange, ctx: &mut Ctx) {
    if value.from > value.to {
        ctx.issue_at(&["to"], "to must not be before from");
    }
}
