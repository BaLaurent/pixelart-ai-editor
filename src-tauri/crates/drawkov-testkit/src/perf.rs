//! Performance harness with p95 KPI probes (TASK-441).
//!
//! All probes exercise drawkov-core + drawkov-render directly (no HTTP).
//! Every public probe function is intentionally synchronous — tokio is not
//! involved here so timings are not inflated by async overhead.
//!
//! # Probe catalogue
//!
//! | Probe | Target | KPI limit |
//! |---|---|---|
//! | [`probe_draw_pixel`] | `CoreSink::submit(DrawPixel)` | 5 ms p95 |
//! | [`probe_set_pixels_1000`] | `CoreSink::submit(SetPixels{1000})` | 20 ms p95 |
//! | [`probe_grid_32`] | `grid_text` on 32×32 window (any doc size) | 10 ms p95 |
//! | [`probe_grid_256doc`] | `grid_text` on 64×64 window of 256×256 doc | 100 ms p95 |
//! | [`probe_preview_256`] | `preview_png` on 256×256 doc | 120 ms p95 |
//! | [`probe_throughput`] | ≥100 ops/s for ≥60 s (#[ignore]) | — |
//!
//! # Usage (Phase 5)
//!
//! ```text
//! cargo test -p drawkov-testkit -- --ignored --test-threads=1
//! ```

use std::time::Instant;

use drawkov_core::{start_engine_blank, CoreSink, DocSnapshot, Engine};
use drawkov_model::{
    Actor, Color, ColorMode, Command, CommandSink, Coord, DocRead, PixelEntry, Settings,
};
use drawkov_render::{grid_text, preview_png, GridWindow};

use crate::kpi::{
    KpiReport, KpiSample, ThroughputResult, DRAW_PIXEL_P95, GRID_256DOC_P95, GRID_32_P95,
    PREVIEW_256_P95, SET_PIXELS_1000_P95, THROUGHPUT_PROBE_SECS,
};

// ─── Engine helpers ───────────────────────────────────────────────────────────

/// Spin up a fresh engine with the given canvas dimensions.
pub fn make_engine(w: u32, h: u32) -> (Engine, CoreSink) {
    let (engine, sink, _rx) = start_engine_blank(
        w,
        h,
        ColorMode::Rgba,
        None,
        Settings::default().history_limit,
    );
    (engine, sink)
}

// Actor used for all perf probes (no history semantics matter for timing).
fn perf_actor() -> Actor {
    Actor::Ai("perf-probe".into())
}

// ─── draw_pixel probe ─────────────────────────────────────────────────────────

/// Probe p95 latency of `draw_pixel` through the Core.
///
/// Runs `n_samples` single-pixel commands on a 32×32 canvas and returns the
/// [`KpiSample`] with all timings.
pub fn probe_draw_pixel(n_samples: usize) -> KpiSample {
    let (_, sink) = make_engine(32, 32);
    let mut sample = KpiSample::new("draw_pixel");
    let actor = perf_actor();

    for i in 0..n_samples {
        let cmd = Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord {
                x: (i % 32) as u32,
                y: (i / 32 % 32) as u32,
            },
            color: Color::Rgba(255, 0, 0, 255),
        };
        let t0 = Instant::now();
        sink.submit(actor.clone(), cmd, None)
            .expect("draw_pixel failed");
        sample.record(t0.elapsed());
    }

    sample
}

// ─── set_pixels (1000 entries) probe ─────────────────────────────────────────

/// Probe p95 latency of `set_pixels` with 1 000 pixel entries through the Core.
pub fn probe_set_pixels_1000(n_samples: usize) -> KpiSample {
    let (_, sink) = make_engine(64, 64);
    let mut sample = KpiSample::new("set_pixels_1000");
    let actor = perf_actor();

    // Build a fixed 1 000-entry pixel batch.
    let pixels: Vec<PixelEntry> = (0u32..1000)
        .map(|i| PixelEntry {
            at: Coord {
                x: i % 64,
                y: (i / 64) % 64,
            },
            color: Color::Rgba(0, 255, 0, 255),
        })
        .collect();

    for _ in 0..n_samples {
        let cmd = Command::SetPixels {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            pixels: pixels.clone(),
        };
        let t0 = Instant::now();
        sink.submit(actor.clone(), cmd, None)
            .expect("set_pixels failed");
        sample.record(t0.elapsed());
    }

    sample
}

// ─── grid_text probes ─────────────────────────────────────────────────────────

/// Probe p95 latency of `grid_text` on a 32×32 window (32×32 document).
pub fn probe_grid_32(n_samples: usize) -> KpiSample {
    let (engine, sink) = make_engine(32, 32);
    // Fill the canvas with a red pixel so the compositor has work to do.
    let actor = perf_actor();
    let _ = sink.submit(
        actor,
        Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x: 0, y: 0 },
            color: Color::Rgba(255, 0, 0, 255),
        },
        None,
    );

    let mut sample = KpiSample::new("grid_32x32");
    let win = GridWindow {
        x: 0,
        y: 0,
        w: 32,
        h: 32,
    };

    for _ in 0..n_samples {
        let snap: DocSnapshot = engine.snapshot();
        let t0 = Instant::now();
        let _ = grid_text(snap.document(), snap.revision(), win);
        sample.record(t0.elapsed());
    }

    sample
}

/// Probe p95 latency of `grid_text` compositing a 256×256 document.
///
/// The grid renderer caps output at 64×64 pixels; this probe measures the
/// *compositing* cost over a 256×256 canvas (the expensive part), which
/// corresponds to the §5.2 256² grid KPI.
pub fn probe_grid_256doc(n_samples: usize) -> KpiSample {
    let (engine, sink) = make_engine(256, 256);
    let actor = perf_actor();
    // Scatter a handful of pixels so the compositor is not a no-op.
    for x in (0u32..256).step_by(8) {
        for y in (0u32..256).step_by(8) {
            let _ = sink.submit(
                actor.clone(),
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x, y },
                    color: Color::Rgba(0, 0, 255, 255),
                },
                None,
            );
        }
    }

    let mut sample = KpiSample::new("grid_256doc_64win");
    // 64×64 window = GRID_CAP — max the renderer will do.
    let win = GridWindow {
        x: 0,
        y: 0,
        w: 64,
        h: 64,
    };

    for _ in 0..n_samples {
        let snap: DocSnapshot = engine.snapshot();
        let t0 = Instant::now();
        let _ = grid_text(snap.document(), snap.revision(), win);
        sample.record(t0.elapsed());
    }

    sample
}

// ─── preview_png probe ────────────────────────────────────────────────────────

/// Probe p95 latency of `preview_png` compositing a 256×256 document.
pub fn probe_preview_256(n_samples: usize) -> KpiSample {
    let (engine, sink) = make_engine(256, 256);
    let actor = perf_actor();
    // Fill the canvas so compositing has real work.
    let pixels: Vec<PixelEntry> = (0u32..256)
        .flat_map(|x| {
            (0u32..256).map(move |y| PixelEntry {
                at: Coord { x, y },
                color: Color::Rgba(100, 150, 200, 255),
            })
        })
        .collect::<Vec<_>>()
        .chunks(1000)
        .flat_map(|chunk| chunk.to_vec())
        .collect();

    // Submit in 1000-px batches to stay within the 100k cap.
    let actor_ref = actor.clone();
    for chunk in pixels.chunks(1000) {
        let _ = sink.submit(
            actor_ref.clone(),
            Command::SetPixels {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                pixels: chunk.to_vec(),
            },
            None,
        );
    }

    let mut sample = KpiSample::new("preview_png_256x256");

    for _ in 0..n_samples {
        let snap: DocSnapshot = engine.snapshot();
        let t0 = Instant::now();
        let _ = preview_png(snap.document(), 0);
        sample.record(t0.elapsed());
    }

    sample
}

// ─── Throughput probe ─────────────────────────────────────────────────────────

/// Sustained throughput probe: drive the Core at maximum rate for
/// [`THROUGHPUT_PROBE_SECS`] seconds and measure ops/s.
///
/// This is a **long-running** probe and must be called under `#[ignore]`.
/// Typical execution: 60-90 seconds.
pub fn probe_throughput() -> ThroughputResult {
    let (_, sink) = make_engine(64, 64);
    let actor = perf_actor();
    let target = std::time::Duration::from_secs(THROUGHPUT_PROBE_SECS);
    let t_start = Instant::now();
    let mut ops: u64 = 0;

    loop {
        let elapsed = t_start.elapsed();
        if elapsed >= target {
            return ThroughputResult::new(ops, elapsed);
        }
        // Alternate between draw_pixel and erase to exercise both paths.
        let cmd = if ops.is_multiple_of(2) {
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord {
                    x: (ops % 64) as u32,
                    y: ((ops / 64) % 64) as u32,
                },
                color: Color::Rgba(255, 128, 0, 255),
            }
        } else {
            Command::Erase {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord {
                    x: (ops % 64) as u32,
                    y: ((ops / 64) % 64) as u32,
                },
            }
        };
        sink.submit(actor.clone(), cmd, None)
            .expect("throughput probe: submit failed");
        ops += 1;
    }
}

// ─── Full perf gate ───────────────────────────────────────────────────────────

/// Run all fast probes and return the [`KpiReport`].
///
/// Does **not** run `probe_throughput` (that is `#[ignore]`-gated).
/// Default sample count: 200 per probe (fast enough for CI cold runners).
pub fn run_kpi_gate(n_samples: usize) -> KpiReport {
    println!("[perf] running {n_samples}-sample KPI gate …");

    let s_draw = probe_draw_pixel(n_samples);
    let s_set = probe_set_pixels_1000(n_samples);
    let s_g32 = probe_grid_32(n_samples);
    let s_g256 = probe_grid_256doc(n_samples);
    let s_prev = probe_preview_256(n_samples);

    let report = KpiReport::from_samples(&[
        (&s_draw, DRAW_PIXEL_P95),
        (&s_set, SET_PIXELS_1000_P95),
        (&s_g32, GRID_32_P95),
        (&s_g256, GRID_256DOC_P95),
        (&s_prev, PREVIEW_256_P95),
    ]);

    report.print();
    report.save_to_target();
    report
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kpi::MIN_THROUGHPUT_OPS_PER_SEC;
    use std::time::Duration;

    /// Fast sanity check: 10 samples of draw_pixel, assert no panics.
    #[test]
    fn draw_pixel_probe_runs() {
        let sample = probe_draw_pixel(10);
        assert_eq!(sample.count(), 10);
        assert!(
            sample.p95() < Duration::from_secs(1),
            "draw_pixel took >1 s — something is very wrong"
        );
    }

    /// Fast sanity check: 5 samples of set_pixels(1000).
    #[test]
    fn set_pixels_probe_runs() {
        let sample = probe_set_pixels_1000(5);
        assert_eq!(sample.count(), 5);
        assert!(sample.p95() < Duration::from_secs(2));
    }

    /// Fast sanity check: grid probes don't panic.
    #[test]
    fn grid_probes_run() {
        let s32 = probe_grid_32(5);
        let s256 = probe_grid_256doc(5);
        assert_eq!(s32.count(), 5);
        assert_eq!(s256.count(), 5);
    }

    /// Fast sanity check: preview probe doesn't panic.
    #[test]
    fn preview_probe_runs() {
        let sample = probe_preview_256(3);
        assert_eq!(sample.count(), 3);
        assert!(sample.p95() < Duration::from_secs(5));
    }

    // ── KPI regression gate (heavy, #[ignore]) ────────────────────────────────

    /// Full KPI gate against §5.2 targets.
    ///
    /// Run with: `cargo test -p drawkov-testkit kpi_gate -- --ignored`
    #[test]
    #[ignore]
    fn kpi_gate_passes_all() {
        let report = run_kpi_gate(500);
        assert!(
            report.all_passed,
            "KPI gate FAILED — see target/kpi-report.json for details"
        );
    }

    /// Sustained throughput ≥ 100 ops/s for ≥ 60 seconds.
    ///
    /// Run with: `cargo test -p drawkov-testkit throughput -- --ignored`
    ///
    /// WARNING: This test takes at least 60 seconds to complete.
    #[test]
    #[ignore]
    fn throughput_meets_kpi() {
        let result = probe_throughput();
        println!(
            "[throughput] {:.1} ops/s over {:.1} s ({} total ops)",
            result.ops_per_sec, result.duration_secs, result.total_ops
        );
        assert!(
            result.passed,
            "throughput {:.1} ops/s < required {:.0} ops/s",
            result.ops_per_sec, MIN_THROUGHPUT_OPS_PER_SEC,
        );
    }
}
