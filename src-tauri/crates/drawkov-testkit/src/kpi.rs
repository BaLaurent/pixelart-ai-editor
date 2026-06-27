//! §5.2 KPI constants and [`KpiReport`] gate (TASK-441).
//!
//! # KPI targets (§5.2)
//!
//! | Operation                   | p95 limit    |
//! |-----------------------------|--------------|
//! | `draw_pixel` (core)         | < 5 ms       |
//! | `set_pixels` 1 000 px       | < 20 ms      |
//! | Grid render 32×32           | < 10 ms      |
//! | Grid render 256×256 (capped)| < 100 ms     |
//! | Preview PNG 256×256         | < 120 ms     |
//!
//! Additionally: sustained throughput ≥ 100 ops/s for ≥ 60 s (see `perf::probe_throughput`).

use serde::{Deserialize, Serialize};
use std::time::Duration;

// ─── KPI limits ───────────────────────────────────────────────────────────────

/// p95 latency limit for `draw_pixel` through the Core (§5.2).
pub const DRAW_PIXEL_P95: Duration = Duration::from_millis(5);

/// p95 latency limit for `set_pixels` (1 000 entries) through the Core (§5.2).
pub const SET_PIXELS_1000_P95: Duration = Duration::from_millis(20);

/// p95 latency limit for `canvas://grid` render at 32×32 (§5.2).
pub const GRID_32_P95: Duration = Duration::from_millis(10);

/// p95 latency limit for `canvas://grid` render at 64×64 (grid cap; §5.2 256² target).
///
/// Note: the grid renderer caps at 64×64 (`GRID_CAP`).  The 256² KPI target refers
/// to the *document* size (compositing cost), not the output grid size.
pub const GRID_256DOC_P95: Duration = Duration::from_millis(100);

/// p95 latency limit for `canvas://preview.png` at 256×256 (§5.2).
pub const PREVIEW_256_P95: Duration = Duration::from_millis(120);

/// Minimum sustained throughput (ops/s) for the throughput probe (§5.2).
pub const MIN_THROUGHPUT_OPS_PER_SEC: f64 = 100.0;

/// Duration of the sustained throughput probe (§5.2).
pub const THROUGHPUT_PROBE_SECS: u64 = 60;

// ─── KpiSample ────────────────────────────────────────────────────────────────

/// A named sequence of latency samples collected by one perf probe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KpiSample {
    pub name: String,
    /// All measured durations in milliseconds.
    pub samples_ms: Vec<f64>,
}

impl KpiSample {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            samples_ms: Vec::new(),
        }
    }

    /// Record one sample.
    pub fn record(&mut self, d: Duration) {
        self.samples_ms.push(d.as_secs_f64() * 1_000.0);
    }

    /// Number of samples.
    pub fn count(&self) -> usize {
        self.samples_ms.len()
    }

    /// p95 latency (linear interpolation on a sorted copy).
    ///
    /// Returns `Duration::ZERO` if no samples.
    pub fn p95(&self) -> Duration {
        if self.samples_ms.is_empty() {
            return Duration::ZERO;
        }
        let mut sorted = self.samples_ms.clone();
        sorted.sort_by(f64::total_cmp);
        let idx = ((sorted.len() as f64) * 0.95) as usize;
        let idx = idx.min(sorted.len() - 1);
        Duration::from_secs_f64(sorted[idx] / 1_000.0)
    }

    /// Mean latency.
    pub fn mean(&self) -> Duration {
        if self.samples_ms.is_empty() {
            return Duration::ZERO;
        }
        let sum: f64 = self.samples_ms.iter().sum();
        Duration::from_secs_f64(sum / self.samples_ms.len() as f64 / 1_000.0)
    }

    /// Check whether p95 is within `limit`.
    pub fn passes(&self, limit: Duration) -> bool {
        self.p95() <= limit
    }
}

// ─── KpiResult ────────────────────────────────────────────────────────────────

/// Pass/fail result for a single KPI probe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KpiResult {
    pub name: String,
    pub p95_ms: f64,
    pub limit_ms: f64,
    pub passed: bool,
    pub sample_count: usize,
}

// ─── KpiReport ────────────────────────────────────────────────────────────────

/// Aggregated KPI report emitted after the perf gate runs.
///
/// Serialized to `target/kpi-report.json` by the perf harness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KpiReport {
    pub results: Vec<KpiResult>,
    pub all_passed: bool,
    pub timestamp: String,
}

impl KpiReport {
    /// Build a report from a list of `(sample, limit)` pairs.
    pub fn from_samples(pairs: &[(&KpiSample, Duration)]) -> Self {
        let results: Vec<KpiResult> = pairs
            .iter()
            .map(|(s, limit)| {
                let p95 = s.p95();
                KpiResult {
                    name: s.name.clone(),
                    p95_ms: p95.as_secs_f64() * 1_000.0,
                    limit_ms: limit.as_secs_f64() * 1_000.0,
                    passed: p95 <= *limit,
                    sample_count: s.count(),
                }
            })
            .collect();

        let all_passed = results.iter().all(|r| r.passed);

        KpiReport {
            results,
            all_passed,
            timestamp: chrono::Utc::now().to_rfc3339(),
        }
    }

    /// Pretty-print the report to stdout.
    pub fn print(&self) {
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("  Drawkov KPI Report — {}", self.timestamp);
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        for r in &self.results {
            let status = if r.passed { "✓ PASS" } else { "✗ FAIL" };
            println!(
                "  [{status}] {name:<35} p95={p95:.2} ms  (limit {limit:.0} ms, n={n})",
                name = r.name,
                p95 = r.p95_ms,
                limit = r.limit_ms,
                n = r.sample_count,
            );
        }
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!(
            "  Overall: {}",
            if self.all_passed {
                "ALL PASS ✓"
            } else {
                "FAILURES DETECTED ✗"
            }
        );
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    }

    /// Persist to `target/kpi-report.json`.  Best-effort (silently ignores I/O errors).
    pub fn save_to_target(&self) {
        let json = match serde_json::to_string_pretty(self) {
            Ok(j) => j,
            Err(_) => return,
        };
        let path = std::path::Path::new("target/kpi-report.json");
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, json);
    }
}

// ─── Throughput probe ─────────────────────────────────────────────────────────

/// Result of the sustained throughput probe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThroughputResult {
    pub ops_per_sec: f64,
    pub total_ops: u64,
    pub duration_secs: f64,
    pub passed: bool,
}

impl ThroughputResult {
    pub fn new(total_ops: u64, elapsed: Duration) -> Self {
        let duration_secs = elapsed.as_secs_f64();
        let ops_per_sec = total_ops as f64 / duration_secs;
        ThroughputResult {
            ops_per_sec,
            total_ops,
            duration_secs,
            passed: ops_per_sec >= MIN_THROUGHPUT_OPS_PER_SEC
                && elapsed >= Duration::from_secs(THROUGHPUT_PROBE_SECS),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kpi_sample_p95_basic() {
        let mut s = KpiSample::new("test");
        // 20 samples: 1..=20 ms
        for i in 1u64..=20 {
            s.record(Duration::from_millis(i));
        }
        // p95 = sample at index floor(20*0.95) = 19 → 20ms when sorted
        let p95 = s.p95();
        assert!(
            p95 >= Duration::from_millis(19) && p95 <= Duration::from_millis(20),
            "unexpected p95: {p95:?}"
        );
    }

    #[test]
    fn kpi_sample_passes_within_limit() {
        let mut s = KpiSample::new("test");
        for _ in 0..100 {
            s.record(Duration::from_millis(4));
        }
        assert!(
            s.passes(Duration::from_millis(5)),
            "4ms should pass 5ms limit"
        );
        assert!(
            !s.passes(Duration::from_millis(3)),
            "4ms should fail 3ms limit"
        );
    }

    #[test]
    fn kpi_report_all_passed() {
        let mut s1 = KpiSample::new("draw_pixel");
        let mut s2 = KpiSample::new("set_pixels");
        for _ in 0..10 {
            s1.record(Duration::from_millis(2));
            s2.record(Duration::from_millis(10));
        }
        let report = KpiReport::from_samples(&[(&s1, DRAW_PIXEL_P95), (&s2, SET_PIXELS_1000_P95)]);
        assert!(report.all_passed);
    }
}
