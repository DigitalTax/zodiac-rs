//! The runtime's `union` with options the generator cannot express (non-literal unions), replayed against
//! Zod (`scripts/runtime-schemas.ts`): first valid, then first dirty with its issues, then "Invalid input".
#![allow(clippy::panic, reason = "test")]
use serde_json::{Map, Value, json};
use zodiac_rs::{Ctx, NumCheck, Parser, StrCheck, int, number, object, outcome, string, union};

fn min5(ctx: &mut Ctx, v: Option<&Value>) -> Option<Value> {
    string(ctx, v, false, &[StrCheck::Min(5, None)]).map(Value::String)
}
fn email(ctx: &mut Ctx, v: Option<&Value>) -> Option<Value> {
    string(ctx, v, false, &[StrCheck::Email(None)]).map(Value::String)
}
fn integer(ctx: &mut Ctx, v: Option<&Value>) -> Option<Value> {
    int(ctx, v, false, &[NumCheck::Int(None)]).map(|n| json!(n))
}
fn max2(ctx: &mut Ctx, v: Option<&Value>) -> Option<Value> {
    string(ctx, v, false, &[StrCheck::Max(2, None)]).map(Value::String)
}
fn min3(ctx: &mut Ctx, v: Option<&Value>) -> Option<Value> {
    string(ctx, v, false, &[StrCheck::Min(3, None)]).map(Value::String)
}
fn num_max1(ctx: &mut Ctx, v: Option<&Value>) -> Option<Value> {
    let max = NumCheck::Max {
        value: 1.0,
        inclusive: true,
        message: None,
    };
    number(ctx, v, false, &[max]).map(|n| json!(n))
}

fn run(f: impl FnOnce(&mut Ctx) -> Option<Value>) -> Value {
    let mut ctx = Ctx::new();
    let out = f(&mut ctx);
    outcome(ctx.finish(out))
}

fn dispatch(module: &str, schema: &str, input: &Value) -> Option<Value> {
    if module != "runtime" {
        return None;
    }
    let v = Some(input);
    Some(match schema {
        "UnionDirty" => {
            let options: [Parser<'_, Value>; 2] = [&min5, &email];
            run(|ctx| union(ctx, v, &options))
        }
        "UnionMixed" => {
            let options: [Parser<'_, Value>; 2] = [&integer, &max2];
            run(|ctx| union(ctx, v, &options))
        }
        "UnionInObject" => run(|ctx| {
            let m = object(ctx, v)?;
            let options: [Parser<'_, Value>; 2] = [&min3, &num_max1];
            let field = ctx.key("v", |ctx| union(ctx, m.get("v"), &options))?;
            Some(Value::Object(Map::from_iter([("v".to_string(), field)])))
        }),
        _ => return None,
    })
}

#[test]
fn union_semantics_match_zod() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/runtime");
    let n = zodiac_rs::conformance::run(&dir.join("cases"), &dir.join("expected"), dispatch)
        .unwrap_or_else(|report| panic!("{report}"));
    assert_eq!(n, 20);
}
