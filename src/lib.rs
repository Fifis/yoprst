//! «Ёпрст»: selective restoration of the letter ё in Russian texts.
//!
//! The crate is divided into layers that depend on one another strictly downwards:
//!
//! * [`rules`]   — linguistic data: the ordered table of regular-expression rules;
//! * [`markup`]  — the spans of a text's markup (Markdown code, addresses, tags) that must stay untouched;
//! * [`engine`]  — compiles the rules once and finds candidate letters in a text, outside those spans;
//! * [`session`] — interactive resolution of ambiguous candidates (decisions, undo, abort) and output assembly;
//! * `web`       — thin `wasm-bindgen` façade over the above, compiled only for `wasm32`.
//!
//! Everything except `web` is ordinary native Rust and is tested with `cargo test`.

pub mod engine;
pub mod markup;
pub mod rules;
pub mod session;

#[cfg(target_arch = "wasm32")]
mod web;
