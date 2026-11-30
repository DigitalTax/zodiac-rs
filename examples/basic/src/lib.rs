//! End-to-end example: `generated/` comes from the Zod schemas in `schemas/` (see the README), and `hooks/`
//! holds the `refine`/`transform`/`preprocess` of those schemas, written by hand.
pub mod generated;
mod hooks;

pub use generated::*;
