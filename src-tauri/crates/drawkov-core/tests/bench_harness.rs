//! KPI micro-bench harness for `drawkov-core`.
//!
//! These tests are tagged `#[ignore]` so they do not run during normal `cargo test`.
//! Run them explicitly:
//! ```sh
//! cargo test -p drawkov-core --test bench_harness -- --ignored --nocapture
//! ```
//!
//! Phase 5 asserts the printed p95 latencies against the KPI targets:
//! - `draw_pixel` p95 < 5 ms
//! - `set_pixels` 1 000 px p95 < 20 ms

use std::time::{Duration, Instant};

use drawkov_core::start_engine_blank;
use drawkov_model::{Actor, Color, ColorMode, Command, CommandSink, Coord, PixelEntry, Settings};

const ITERATIONS: usize = 1_000;

fn percentile(mut samples: Vec<Duration>, pct: f64) -> Duration {
    samples.sort_unstable();
    let idx = ((pct / 100.0) * samples.len() as f64) as usize;
    samples[idx.min(samples.len() - 1)]
}

// ─── draw_pixel bench ─────────────────────────────────────────────────────

/// KPI: `draw_pixel` p95 < 5 ms (§ TASK-202 acceptance).
///
/// Measures end-to-end submit latency including queue + applier round-trip.
#[test]
#[ignore]
fn bench_draw_pixel_p95() {
    let (_, sink, _rx) = start_engine_blank(
        64,
        64,
        ColorMode::Rgba,
        None,
        Settings::default().history_limit,
    );

    // Warm up.
    for _ in 0..50 {
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(0, 0, 0, 255),
            },
            None,
        )
        .unwrap();
    }

    let mut samples = Vec::with_capacity(ITERATIONS);
    for i in 0..ITERATIONS {
        let x = (i as u32) % 64;
        let y = ((i / 64) as u32) % 64;
        let t0 = Instant::now();
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x, y },
                color: Color::Rgba(i as u8, 0, 0, 255),
            },
            None,
        )
        .unwrap();
        samples.push(t0.elapsed());
    }

    let p50 = percentile(samples.clone(), 50.0);
    let p95 = percentile(samples.clone(), 95.0);
    let p99 = percentile(samples, 99.0);

    println!("\n=== draw_pixel bench ({ITERATIONS} iterations) ===");
    println!("  p50 = {:>8.3} µs", p50.as_secs_f64() * 1_000_000.0);
    println!("  p95 = {:>8.3} µs", p95.as_secs_f64() * 1_000_000.0);
    println!("  p99 = {:>8.3} µs", p99.as_secs_f64() * 1_000_000.0);
    println!("  KPI target: p95 < 5 ms");

    // Soft assertion (not enforced until Phase 5 on the reference runner).
    assert!(
        p95 < Duration::from_millis(5),
        "draw_pixel p95 {p95:?} exceeds 5 ms KPI — investigate before Phase 5"
    );
}

// ─── set_pixels 1 000 px bench ────────────────────────────────────────────

/// KPI: `set_pixels` 1 000 px p95 < 20 ms (§ TASK-204 acceptance).
///
/// Measures end-to-end submit latency for a 1 000-entry atomic batch.
#[test]
#[ignore]
fn bench_set_pixels_1000px_p95() {
    let (_, sink, _rx) = start_engine_blank(
        64,
        64,
        ColorMode::Rgba,
        None,
        Settings::default().history_limit,
    );

    // Build a 1 000-entry batch touching unique pixels.
    let batch: Vec<PixelEntry> = (0..1_000u32)
        .map(|i| PixelEntry {
            at: Coord {
                x: i % 64,
                y: (i / 64) % 64,
            },
            color: Color::Rgba((i % 256) as u8, ((i >> 8) % 256) as u8, 0, 255),
        })
        .collect();

    // Warm up.
    for _ in 0..10 {
        sink.submit(
            Actor::Human,
            Command::SetPixels {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                pixels: batch.clone(),
            },
            None,
        )
        .unwrap();
    }

    let mut samples = Vec::with_capacity(ITERATIONS);
    for _ in 0..ITERATIONS {
        let t0 = Instant::now();
        sink.submit(
            Actor::Human,
            Command::SetPixels {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                pixels: batch.clone(),
            },
            None,
        )
        .unwrap();
        samples.push(t0.elapsed());
    }

    let p50 = percentile(samples.clone(), 50.0);
    let p95 = percentile(samples.clone(), 95.0);
    let p99 = percentile(samples, 99.0);

    println!("\n=== set_pixels 1 000 px bench ({ITERATIONS} iterations) ===");
    println!("  p50 = {:>8.3} µs", p50.as_secs_f64() * 1_000_000.0);
    println!("  p95 = {:>8.3} µs", p95.as_secs_f64() * 1_000_000.0);
    println!("  p99 = {:>8.3} µs", p99.as_secs_f64() * 1_000_000.0);
    println!("  KPI target: p95 < 20 ms");

    assert!(
        p95 < Duration::from_millis(20),
        "set_pixels p95 {p95:?} exceeds 20 ms KPI — investigate before Phase 5"
    );
}
