//! The hooks of `schemas/index.ts`, written to do exactly what the JS functions do.
// Hook names contain `__` (schema__path__kind_n), and their signatures are fixed by the generated code.
#![allow(
    non_snake_case,
    clippy::needless_pass_by_value,
    clippy::ptr_arg,
    clippy::trivially_copy_pass_by_ref,
    clippy::unnecessary_wraps,
    clippy::ref_option,
    reason = "signatures are fixed by the generated code"
)]
use crate::generated::adversarial::{
    ArrAbortRefine, BiRefinedParent, BiShareRefined, BiTransformedParent, ObjRefineRuns,
    ObjTransformDirty, SuperRefinePath, UnionTransform,
};
use serde_json::Value;
use zodiac_rs::Ctx;

/// `tagSchema`: `.refine(s => !s.includes(" "), "no spaces")`.
pub fn tag__refine_0(value: &String, ctx: &mut Ctx) {
    if value.contains(' ') {
        ctx.issue("no spaces");
    }
}

/// `.refine(() => false, "refine ran")`: shows whether the refine was reached.
pub fn arr_abort_refine__refine_0(_value: &ArrAbortRefine, ctx: &mut Ctx) {
    ctx.issue("refine ran");
}

/// `` .transform(s => `${s}!`) ``.
pub fn arr_transform_dirty__item__transform_0(value: String, _ctx: &mut Ctx) -> String {
    format!("{value}!")
}

/// `.refine(() => false, "refine ran")`.
pub fn arr_transform_dirty__refine_0(_value: &Vec<String>, ctx: &mut Ctx) {
    ctx.issue("refine ran");
}

/// `.refine(() => false, { message: "refine ran", path: ["b"] })`.
pub fn obj_refine_runs__refine_0(_value: &ObjRefineRuns, ctx: &mut Ctx) {
    ctx.issue_at(&["b"], "refine ran");
}

/// `.transform(s => s.toUpperCase())`.
pub fn obj_transform_dirty__a__transform_0(value: String, _ctx: &mut Ctx) -> String {
    value.to_uppercase()
}

/// `.refine(() => false, "refine ran")`.
pub fn obj_transform_dirty__refine_0(_value: &ObjTransformDirty, ctx: &mut Ctx) {
    ctx.issue("refine ran");
}

/// `z.preprocess(v => v === undefined ? "filled" : v, ...)`.
pub fn preprocess_absent__a__preprocess_0(value: Option<Value>, _ctx: &mut Ctx) -> Option<Value> {
    Some(value.unwrap_or_else(|| Value::String("filled".into())))
}

/// `z.preprocess(v => typeof v === "string" ? v.split(",") : v, ...)`.
pub fn preprocess_split__preprocess_0(value: Option<Value>, _ctx: &mut Ctx) -> Option<Value> {
    match value {
        Some(Value::String(s)) => Some(Value::Array(
            s.split(',').map(|p| Value::String(p.to_string())).collect(),
        )),
        other => other,
    }
}

/// `.refine(s => s.length > 1, "too short")`.
pub fn refine_chain__refine_0(value: &String, ctx: &mut Ctx) {
    if zodiac_rs::js::length(value) <= 1 {
        ctx.issue("too short");
    }
}

/// `.refine(s => s !== "no", "not no")`.
pub fn refine_chain__refine_1(value: &String, ctx: &mut Ctx) {
    if value == "no" {
        ctx.issue("not no");
    }
}

/// `.refine(v => v !== undefined, "required by refine")`.
pub fn refine_on_optional__a__refine_0(value: &Option<String>, ctx: &mut Ctx) {
    if value.is_none() {
        ctx.issue("required by refine");
    }
}

/// The `superRefine` of `superRefinePathSchema`.
pub fn super_refine_path__refine_0(value: &SuperRefinePath, ctx: &mut Ctx) {
    if value.from > value.to {
        ctx.issue_at(&["from"], "from after to");
    }
    if value.to - value.from > 10.0 {
        ctx.issue("range too long");
    }
}

/// `.refine(s => s !== "bad", "bad")`.
pub fn transform_after_refine__refine_0(value: &String, ctx: &mut Ctx) {
    if value == "bad" {
        ctx.issue("bad");
    }
}

/// `.transform(s => s.length)` (UTF-16 units).
pub fn transform_after_refine__transform_0(value: String, _ctx: &mut Ctx) -> i64 {
    i64::try_from(zodiac_rs::js::length(&value)).unwrap_or(i64::MAX)
}

/// `.refine(n => n < 5, "long")`.
pub fn transform_after_refine__refine_1(value: &i64, ctx: &mut Ctx) {
    if *value >= 5 {
        ctx.issue("long");
    }
}

/// `.transform(s => s.length)` (UTF-16 units).
pub fn transform_change_type__len__transform_0(value: String, _ctx: &mut Ctx) -> i64 {
    i64::try_from(zodiac_rs::js::length(&value)).unwrap_or(i64::MAX)
}

/// `.transform(v => v === "on")`.
pub fn union_transform__transform_0(value: UnionTransform, _ctx: &mut Ctx) -> bool {
    value == UnionTransform::On
}

/// `` `saw ${String(v)}` `` of the bounded-int schemas.
fn saw(ctx: &mut Ctx, v: f64) {
    ctx.issue(format!("saw {}", zodiac_rs::js::format_number(v)));
}

/// `superRefine((n, ctx) => ctx.addIssue({ message: seen(n) }))`.
pub fn bi_refined__refine_0(value: &f64, ctx: &mut Ctx) {
    saw(ctx, *value);
}

/// The same on the object: `seen(v.n)`.
pub fn bi_refined_parent__refine_0(value: &BiRefinedParent, ctx: &mut Ctx) {
    saw(ctx, value.n);
}

/// `seen(a.join("|"))`.
pub fn bi_array_refined__refine_0(value: &Vec<f64>, ctx: &mut Ctx) {
    let joined: Vec<String> = value
        .iter()
        .map(|n| zodiac_rs::js::format_number(*n))
        .collect();
    ctx.issue(format!("saw {}", joined.join("|")));
}

/// `seen(n)` with `n` possibly `undefined`.
pub fn bi_optional_refined__n__refine_0(value: &Option<f64>, ctx: &mut Ctx) {
    match value {
        Some(n) => saw(ctx, *n),
        None => ctx.issue("saw undefined"),
    }
}

/// `seen(v.id)` on the shared definition.
pub fn bi_share_refined__refine_0(value: &BiShareRefined, ctx: &mut Ctx) {
    saw(ctx, value.id);
}

/// `` .transform(v => `n=${String(v.n)}`) ``.
pub fn bi_transformed_parent__transform_0(value: BiTransformedParent, _ctx: &mut Ctx) -> String {
    format!("n={}", zodiac_rs::js::format_number(value.n))
}

/// `z.preprocess(v => v, ...)`.
pub fn bi_preprocess__preprocess_0(value: Option<Value>, _ctx: &mut Ctx) -> Option<Value> {
    value
}
