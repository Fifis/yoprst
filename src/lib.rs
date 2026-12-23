//! «Ёпрст»: selective restoration of the letter ё in Russian texts.
//!
//! The crate is divided into layers that depend on one another strictly downwards:
//!
//! * [`rules`]   — linguistic data: the rule groups (one per embedded dictionary) and the declension endings;
//! * [`dictionary`] — parses the dictionaries and glues stems to endings, making numbered ё groups;
//! * [`formats`] — the four formats of the page (plain text, Markdown, HTML, LaTeX): their markup and the conversion
//!   of the result between them, shared with the reflower;
//! * [`markup`]  — the spans of a text that must stay untouched: its markup (Markdown code, addresses, tags) and the
//!   words with a stress mark;
//! * [`engine`]  — compiles the patterns once and finds candidate letters in a text, word by word, outside those
//!   spans;
//! * [`session`] — interactive resolution of ambiguous candidates (decisions, undo, abort) and output assembly;
//! * `web`       — thin `wasm-bindgen` façade over the above, compiled only for `wasm32`.
//!
//! Everything except `web` is ordinary native Rust and is tested with `cargo test`.

pub mod dictionary;
pub mod engine;
pub mod formats;
pub mod markup;
pub mod rules;
pub mod session;

#[cfg(target_arch = "wasm32")]
mod web;
