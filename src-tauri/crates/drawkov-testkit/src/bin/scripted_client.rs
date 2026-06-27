//! `scripted-client` — CLI entry point for the §10.5 reference scenario.
//!
//! Connects to a running Drawkov app, runs the scripted MCP scenario,
//! and exits 0 on success / 1 on failure.
//!
//! Usage:
//! ```text
//! cargo run -p drawkov-testkit --bin scripted-client -- --port 3000 --token <bearer-token>
//! ```
//!
//! # Phase-5 notes
//!
//! The orchestrator should:
//! 1. Start the Drawkov app (headless / background).
//! 2. Wait for the MCP server to become reachable (poll `/mcp` with a HEAD or
//!    lightweight POST until it returns a non-connection-refused response).
//! 3. Run: `cargo run -p drawkov-testkit --bin scripted-client -- --port <N> --token <tok>`
//! 4. Inspect exit code: 0 = scenario passed, 1 = scenario failed.

use std::process;

use drawkov_testkit::client::{McpClientConfig, McpTestClient};
use drawkov_testkit::scenario::run_reference_scenario;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();

    let port = args
        .windows(2)
        .find(|w| w[0] == "--port")
        .and_then(|w| w[1].parse::<u16>().ok())
        .unwrap_or(3000);

    let token = args
        .windows(2)
        .find(|w| w[0] == "--token")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| {
            eprintln!("[scripted-client] WARNING: no --token provided; using empty string");
            String::new()
        });

    println!("[scripted-client] connecting to 127.0.0.1:{port}");

    let config = McpClientConfig::localhost(port, token);
    let mut client = McpTestClient::new(config);

    match run_reference_scenario(&mut client).await {
        Ok(report) => {
            println!(
                "[scripted-client] PASS — {} v{} (protocol {}) final_rev={}",
                report.server_name,
                report.server_version,
                report.protocol_version,
                report.final_revision,
            );
            process::exit(0);
        }
        Err(e) => {
            eprintln!("[scripted-client] FAIL: {e}");
            process::exit(1);
        }
    }
}
