//! `drawkov-macros` — command recording and deterministic replay.
//!
//! Three public modules:
//! - [`record`] — [`Recorder`] captures a live command stream into a [`MacroDef`].
//! - [`replay`] — [`play`] feeds a [`MacroDef`] back through a [`CommandSink`].
//! - [`manage`] — name validation and lossless JSON import/export for [`MacroDef`]s.
//!
//! This crate never imports `drawkov-core`; all behaviour is expressed against the
//! `drawkov-model` seam traits (`CommandSink`).

pub mod manage;
pub mod record;
pub mod replay;
