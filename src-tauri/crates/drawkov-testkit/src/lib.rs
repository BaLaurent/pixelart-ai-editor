//! `drawkov-testkit` — deterministic scripted MCP client, performance harness,
//! fixture builders, and KPI assertions for Drawkov integration testing.
//!
//! # Module layout
//!
//! - [`client`] — Streamable-HTTP MCP client (reqwest, no LLM).
//! - [`scenario`] — §10.5 reference scenario: 16×16 character + 4-frame walk.
//! - [`perf`] — p95 latency probes against drawkov-core + render, KPI assertions.
//! - [`kpi`] — KPI constants (§5.2) and the [`KpiReport`] gate.
//! - [`fixtures`] — programmatic fixture builders for documents, pixels, macros.
//!
//! # Phase-5 execution notes
//!
//! - **Scripted client**: `cargo run -p drawkov-testkit --bin scripted-client -- --port <N> --token <tok>`
//! - **Perf gate**: `cargo test -p drawkov-testkit -- --ignored --test-threads=1`
//!   (all heavy tests are `#[ignore]`; perf gate emits `target/kpi-report.json`)

pub mod client;
pub mod fixtures;
pub mod kpi;
pub mod perf;
pub mod scenario;
