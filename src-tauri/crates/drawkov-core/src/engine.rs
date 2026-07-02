//! Engine, `DocSnapshot`, and `CoreSink`.
//!
//! ## Threading model
//!
//! ```text
//! ┌──────────────────────────────────────────────────────────┐
//! │                    Engine (main / UI thread)              │
//! │  Arc<RwLock<Document>>   Arc<AtomicU64> revision         │
//! │            │ read guard for snapshot              │       │
//! │            ▼                                             │
//! │        DocSnapshot ──────────── impl DocRead             │
//! └──────────────────────────────────────────────────────────┘
//!         ▲ (write lock held exclusively by applier)
//!         │
//!  ┌──────┴──────────────────────────────────────────────┐
//!  │               Applier thread                         │
//!  │  consumes Receiver<Envelope>  →  writes Document     │
//!  │  increments AtomicU64 revision                       │
//!  └──────────────────────────────────────────────────────┘
//!         ▲  (SyncSender<Envelope>)
//!         │
//!  CoreSink::submit()  ─  impl CommandSink
//! ```

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};

use drawkov_model::{
    Actor, Color, ColorMode, Command, CommandSink, CoreError, DocInfo, DocRead, Document,
    FrameInfo, HistoryRead, HistorySummary, LayerInfo, Palette, PaletteInfo, Receipt, Revision,
    SelectionInfo, SelectionMask, SelectionRead, TagInfo,
};
use parking_lot::RwLock;

use crate::applier::{create_initial_document, spawn_applier};
use crate::history::RollbackMode;
use crate::ops::pixels::get_pixels_from_doc;
use crate::queue::{Envelope, UpdateNotification};

// ─── DocSnapshot ───────────────────────────────────────────────────────────

/// A consistent, point-in-time snapshot of the document.
///
/// Created by [`Engine::snapshot`].  Implements [`DocRead`] so it can be passed
/// to the MCP layer, the render compositor, or the export pipeline.
///
/// All methods read from the owned clone — no lock is held after construction.
pub struct DocSnapshot {
    doc: Document,
    revision: Revision,
}

impl DocSnapshot {
    fn new(doc: Document, revision: Revision) -> Self {
        DocSnapshot { doc, revision }
    }

    /// Borrow the held document directly (compositor / exporter use).
    ///
    /// Available only on the concrete `DocSnapshot`, never through `dyn DocRead`,
    /// so trait-object callers cannot rely on a borrow a live reader can't give.
    pub fn document(&self) -> &Document {
        &self.doc
    }
}

impl DocRead for DocSnapshot {
    fn info(&self) -> DocInfo {
        DocInfo::from_document(&self.doc, self.revision)
    }

    fn revision(&self) -> Revision {
        self.revision
    }

    fn layers(&self) -> Vec<LayerInfo> {
        self.doc.layers.iter().map(LayerInfo::from_layer).collect()
    }

    fn frames(&self) -> Vec<FrameInfo> {
        self.doc.frames.iter().map(FrameInfo::from_frame).collect()
    }

    fn palette(&self) -> PaletteInfo {
        PaletteInfo::from_palette(&self.doc.palette)
    }

    fn tags(&self) -> Vec<TagInfo> {
        self.doc.tags.iter().map(TagInfo::from_tag).collect()
    }

    fn get_pixels_at(
        &self,
        frame: Option<usize>,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<Color>, CoreError> {
        get_pixels_from_doc(&self.doc, frame, x, y, w, h)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_layer_pixels_at(
        &self,
        layer_id: Option<&str>,
        layer_name: Option<&str>,
        frame: Option<usize>,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<Color>, CoreError> {
        let layer_idx =
            crate::validate::resolve_layer_ref(None, layer_id, layer_name, false, &self.doc)?;
        let frame_idx = frame.unwrap_or(self.doc.active_frame);
        if frame_idx >= self.doc.frames.len() {
            return Err(CoreError::NotFound(format!("frame {frame_idx}")));
        }
        if w == 0 || h == 0 {
            return Ok(Vec::new());
        }
        if x.saturating_add(w) > self.doc.width || y.saturating_add(h) > self.doc.height {
            return Err(CoreError::InvalidParams(format!(
                "region ({x},{y},{w},{h}) exceeds canvas {}×{}",
                self.doc.width, self.doc.height
            )));
        }
        let mode = self.doc.color_mode;
        let rgba = crate::ops::pixels::get_cel_pixels_rect_from_doc(
            &self.doc, layer_idx, frame_idx, x, y, w, h,
        );
        let colors = rgba
            .chunks_exact(4)
            .map(|c| crate::ops::pixels::raw_to_color([c[0], c[1], c[2], c[3]], mode))
            .collect();
        Ok(colors)
    }

    fn get_pixels(&self, x: u32, y: u32, w: u32, h: u32) -> Result<Vec<Color>, CoreError> {
        get_pixels_from_doc(&self.doc, None, x, y, w, h)
    }

    fn document_owned(&self) -> Document {
        self.doc.clone()
    }
}

// ─── Engine ────────────────────────────────────────────────────────────────

/// Core engine handle.
///
/// Provides read access to the live document via [`Engine::snapshot`] and
/// exposes the raw `Arc<RwLock<Document>>` for Phase-4 wiring (persistence,
/// render, auto-save).
///
/// **The applier thread is the SOLE WRITER.**  External code must never call
/// `doc_arc().write()` for pixel mutations; route all mutations through
/// [`CoreSink::submit`] instead.
pub struct Engine {
    doc: Arc<RwLock<Document>>,
    revision: Arc<AtomicU64>,
    /// Sender half of the envelope channel; retained so the applier stays alive.
    _sender: mpsc::SyncSender<Envelope>,
}

impl Engine {
    /// Take a consistent, lock-free snapshot of the document.
    ///
    /// Briefly acquires the read lock, clones the document and current revision,
    /// then releases the lock.  The returned [`DocSnapshot`] can be used freely
    /// without holding any lock.
    pub fn snapshot(&self) -> DocSnapshot {
        let guard = self.doc.read();
        let rev = self.revision.load(Ordering::SeqCst);
        DocSnapshot::new(guard.clone(), rev)
    }

    /// The current document revision (atomic read, no lock).
    pub fn current_revision(&self) -> Revision {
        self.revision.load(Ordering::SeqCst)
    }

    /// Direct `Arc` to the live document for Phase-4 wiring.
    ///
    /// **Do not call `.write()` on this for pixel mutations.**
    /// Use `CoreSink::submit` instead.
    pub fn doc_arc(&self) -> Arc<RwLock<Document>> {
        Arc::clone(&self.doc)
    }

    /// Direct `Arc` to the revision counter for Phase-4 wiring.
    pub fn revision_arc(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.revision)
    }
}

// ─── CoreSink ──────────────────────────────────────────────────────────────

/// The `CommandSink` implementation: a cloneable sender wrapper.
///
/// Every call to [`submit`][CoreSink::submit] enqueues a [`Envelope::Command`]
/// and blocks until the applier thread replies.  The reply channel is zero-capacity
/// (`sync_channel(0)`) — the applier must call `reply.send(…)` before the
/// caller unblocks.
#[derive(Clone)]
pub struct CoreSink {
    sender: mpsc::SyncSender<Envelope>,
}

impl CommandSink for CoreSink {
    fn submit(
        &self,
        actor: Actor,
        cmd: Command,
        expected_revision: Option<Revision>,
    ) -> Result<Receipt, CoreError> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(0);
        let env = crate::queue::CommandEnvelope {
            actor,
            cmd,
            expected_revision,
            reply: reply_tx,
        };
        self.sender
            .send(Envelope::Command(env))
            .map_err(|_| CoreError::InvalidParams("engine is shut down".into()))?;
        reply_rx
            .recv()
            .map_err(|_| CoreError::InvalidParams("engine is shut down".into()))?
    }
}

impl CoreSink {
    /// Roll back all commands from `actor` according to `mode`.
    ///
    /// Enqueues a [`Envelope::Rollback`] and blocks until the applier confirms.
    /// Used by the app-shell on client disconnect or AI panic.
    pub fn rollback_actor(&self, actor: Actor, mode: RollbackMode) {
        let (reply_tx, reply_rx) = mpsc::sync_channel(0);
        let _ = self.sender.send(Envelope::Rollback {
            actor,
            mode,
            reply: reply_tx,
        });
        let _ = reply_rx.recv(); // ignore error — applier may have exited
    }
}

impl HistoryRead for CoreSink {
    fn history(&self, actor: Option<Actor>, offset: usize, limit: usize) -> Vec<HistorySummary> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(0);
        if self
            .sender
            .send(Envelope::QueryHistory {
                actor,
                offset,
                limit,
                reply: reply_tx,
            })
            .is_err()
        {
            return Vec::new(); // engine shut down
        }
        reply_rx.recv().unwrap_or_default()
    }
}

impl SelectionRead for CoreSink {
    fn selection(&self) -> Option<SelectionInfo> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(0);
        if self
            .sender
            .send(Envelope::QuerySelection { reply: reply_tx })
            .is_err()
        {
            return None; // engine shut down
        }
        reply_rx.recv().unwrap_or(None)
    }

    fn selection_mask(&self) -> Option<SelectionMask> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(0);
        if self
            .sender
            .send(Envelope::QuerySelectionMask { reply: reply_tx })
            .is_err()
        {
            return None; // engine shut down
        }
        reply_rx.recv().unwrap_or(None)
    }
}

// ─── Factory ───────────────────────────────────────────────────────────────

/// Construct an `Engine`, spawn the applier thread, and return all public handles.
///
/// # Parameters
/// - `doc` — the initial document state.
/// - `history_limit` — maximum undo depth (use `Settings.history_limit`).
///
/// # Returns
/// `(Engine, CoreSink, Receiver<UpdateNotification>)`
///
/// - **`Engine`** — read access + raw Arc for Phase-4 wiring.
/// - **`CoreSink`** — cloneable `CommandSink` for MCP, macros, and UI.
/// - **`Receiver<UpdateNotification>`** — drain after each repaint cycle.
///
/// # Phase-4 wiring notes
/// ```rust,ignore
/// let (engine, sink, updates) = start_engine(doc, settings.history_limit);
///
/// // Wrap in Arc for shared ownership:
/// let sink: Arc<dyn CommandSink> = Arc::new(sink);
///
/// // For read access anywhere:
/// let snap = engine.snapshot();   // -> impl DocRead
///
/// // For render / persistence (direct Arc):
/// let doc_arc = engine.doc_arc();
/// let rev_arc = engine.revision_arc();
///
/// // UI update loop (drain + re-render):
/// while let Ok(notif) = updates.try_recv() { /* schedule repaint */ }
/// ```
pub fn start_engine(
    doc: Document,
    history_limit: usize,
) -> (Engine, CoreSink, mpsc::Receiver<UpdateNotification>) {
    let doc_arc = Arc::new(RwLock::new(doc));
    let revision = Arc::new(AtomicU64::new(0));

    // Bounded channel of 256 so producers never block on a temporarily busy applier.
    let (cmd_tx, cmd_rx) = mpsc::sync_channel::<Envelope>(256);
    let (update_tx, update_rx) = mpsc::channel::<UpdateNotification>();

    spawn_applier(
        Arc::clone(&doc_arc),
        Arc::clone(&revision),
        cmd_rx,
        update_tx,
        history_limit,
    );

    let engine = Engine {
        doc: Arc::clone(&doc_arc),
        revision: Arc::clone(&revision),
        _sender: cmd_tx.clone(),
    };
    let sink = CoreSink { sender: cmd_tx };

    (engine, sink, update_rx)
}

/// Convenience constructor: create a blank document and start the engine.
///
/// Equivalent to `start_engine(create_initial_document(w, h, mode, palette), limit)`.
pub fn start_engine_blank(
    width: u32,
    height: u32,
    mode: ColorMode,
    palette: Option<Palette>,
    history_limit: usize,
) -> (Engine, CoreSink, mpsc::Receiver<UpdateNotification>) {
    let doc = create_initial_document(width, height, mode, palette);
    start_engine(doc, history_limit)
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{Color, ColorMode, Command, Coord, DocRead, PixelEntry, Settings};

    fn settings() -> usize {
        Settings::default().history_limit
    }

    // TC-ENG-01: DocSnapshot reflects current document.
    #[test]
    fn snapshot_reflects_document() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());

        // Draw a pixel and check the snapshot reflects it.
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 5, y: 7 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            None,
        )
        .unwrap();

        let snap = engine.snapshot();
        let pixels = snap.get_pixels(5, 7, 1, 1).unwrap();
        assert_eq!(pixels, vec![Color::Rgba(255, 0, 0, 255)]);
        assert_eq!(snap.revision(), 1);
    }

    // TC-ENG-02: Revision monotonically increases.
    #[test]
    fn revision_monotonic() {
        let (_engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());

        for i in 0u32..10 {
            let receipt = sink
                .submit(
                    Actor::Human,
                    Command::DrawPixel {
                        layer: None,
                        layer_id: None,
                        layer_name: None,
                        frame: None,
                        at: Coord { x: i % 8, y: 0 },
                        color: Color::Rgba(i as u8, 0, 0, 255),
                    },
                    None,
                )
                .unwrap();
            assert_eq!(
                receipt.revision,
                i as u64 + 1,
                "revision should be {}",
                i + 1
            );
        }
    }

    // TC-ENG-03: StaleRevision check.
    #[test]
    fn stale_revision_rejected() {
        let (_engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());

        // First command succeeds.
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(1, 2, 3, 255),
            },
            None,
        )
        .unwrap();

        // Second command with stale expected_revision = 0 → rejected.
        let err = sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 1, y: 0 },
                color: Color::Rgba(4, 5, 6, 255),
            },
            Some(0), // stale — current is 1
        );
        assert!(matches!(
            err,
            Err(CoreError::StaleRevision {
                expected: 0,
                actual: 1
            })
        ));
    }

    // TC-ENG-DIRTY: the post-commit notification carries a precise cel-dirty hint.
    #[test]
    fn dirty_hint_pixel_selection_and_structural() {
        let (_engine, sink, rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());

        // 1. SetPixels of a scattered set → bbox = min/max envelope on the right cel.
        sink.submit(
            Actor::Human,
            Command::SetPixels {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                pixels: vec![
                    PixelEntry {
                        at: Coord { x: 2, y: 3 },
                        color: Color::Rgba(1, 2, 3, 255),
                    },
                    PixelEntry {
                        at: Coord { x: 9, y: 5 },
                        color: Color::Rgba(4, 5, 6, 255),
                    },
                    PixelEntry {
                        at: Coord { x: 5, y: 8 },
                        color: Color::Rgba(7, 8, 9, 255),
                    },
                ],
            },
            None,
        )
        .unwrap();
        let notif = rx.recv().unwrap();
        let d = notif.dirty.expect("pixel edit must report a dirty cel");
        assert_eq!((d.layer, d.frame), (0, 0));
        // x ∈ [2,9] → (x=2, w=8); y ∈ [3,8] → (y=3, h=6).
        assert_eq!(d.rect, (2, 3, 8, 6));

        // 2. ClearSelection is cel-neutral → zero-size rect (no cel work).
        sink.submit(Actor::Human, Command::ClearSelection, None)
            .unwrap();
        let notif = rx.recv().unwrap();
        let d = notif
            .dirty
            .expect("selection edit still reports a (zero-rect) hint");
        assert_eq!(d.rect, (0, 0, 0, 0));

        // 3. A structural layer op → None (full reload).
        sink.submit(
            Actor::Human,
            Command::NewLayer {
                name: None,
                above: None,
            },
            None,
        )
        .unwrap();
        let notif = rx.recv().unwrap();
        assert!(
            notif.dirty.is_none(),
            "structural op must force a full reload"
        );
    }

    // TC-ENG-04: N producers → all applied, revision = N*M, per-producer order preserved.
    #[test]
    fn n_producers_all_applied() {
        use std::sync::Arc;

        const N_THREADS: usize = 4;
        const CMDS_PER_THREAD: u32 = 25;

        let (engine, sink, _rx) = start_engine_blank(
            N_THREADS as u32 * CMDS_PER_THREAD,
            1,
            ColorMode::Rgba,
            None,
            1000,
        );
        let sink = Arc::new(sink);

        let mut handles = Vec::new();
        for t in 0..N_THREADS {
            let sink = Arc::clone(&sink);
            handles.push(std::thread::spawn(move || {
                let mut revisions = Vec::new();
                for i in 0..CMDS_PER_THREAD {
                    let x = t as u32 * CMDS_PER_THREAD + i;
                    let receipt = sink
                        .submit(
                            Actor::Ai(format!("thread-{t}")),
                            Command::DrawPixel {
                                layer: None,
                                layer_id: None,
                                layer_name: None,
                                frame: None,
                                at: Coord { x, y: 0 },
                                color: Color::Rgba(t as u8, i as u8, 0, 255),
                            },
                            None,
                        )
                        .unwrap();
                    revisions.push(receipt.revision);
                }
                revisions
            }));
        }

        let all_revisions: Vec<Vec<u64>> = handles.into_iter().map(|h| h.join().unwrap()).collect();

        // Per-producer revisions must be strictly increasing (FIFO within a producer).
        for revs in &all_revisions {
            for w in revs.windows(2) {
                assert!(
                    w[1] > w[0],
                    "per-producer revisions must be strictly increasing"
                );
            }
        }

        // All N*M distinct revisions must have been issued.
        let mut flat: Vec<u64> = all_revisions.into_iter().flatten().collect();
        flat.sort_unstable();
        let expected_total = N_THREADS as u64 * CMDS_PER_THREAD as u64;
        assert_eq!(flat.len(), expected_total as usize);
        // Revisions span [1..N*M] (no gaps, no duplicates).
        assert_eq!(*flat.first().unwrap(), 1);
        assert_eq!(*flat.last().unwrap(), expected_total);
        assert_eq!(
            flat.windows(2).filter(|w| w[1] != w[0] + 1).count(),
            0,
            "all revisions 1..N*M must appear exactly once"
        );

        // Each pixel must have been written (snapshot check).
        let snap = engine.snapshot();
        assert_eq!(snap.revision(), expected_total);
    }

    // TC-ENG-05: Undo/redo round-trip through the queue.
    #[test]
    fn undo_redo_via_sink() {
        let (engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());

        // Draw.
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 3, y: 3 },
                color: Color::Rgba(10, 20, 30, 255),
            },
            None,
        )
        .unwrap();
        assert_eq!(
            engine.snapshot().get_pixels(3, 3, 1, 1).unwrap(),
            vec![Color::Rgba(10, 20, 30, 255)]
        );

        // Undo → transparent.
        sink.submit(Actor::Human, Command::Undo, None).unwrap();
        assert_eq!(
            engine.snapshot().get_pixels(3, 3, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 0, 0)]
        );

        // Redo → red again.
        sink.submit(Actor::Human, Command::Redo, None).unwrap();
        assert_eq!(
            engine.snapshot().get_pixels(3, 3, 1, 1).unwrap(),
            vec![Color::Rgba(10, 20, 30, 255)]
        );
    }

    // TC-ENG-06: Phase-3 layer commands work end-to-end.
    #[test]
    fn phase3_layer_commands_work() {
        let (engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());
        let r = sink.submit(
            Actor::Human,
            Command::NewLayer {
                name: Some("X".into()),
                above: None,
            },
            None,
        );
        assert!(r.is_ok(), "NewLayer should succeed: {r:?}");
        let snap = engine.snapshot();
        assert_eq!(snap.layers().len(), 2, "two layers after NewLayer");
        assert_eq!(snap.layers()[1].name, "X");
    }

    // TC-ENG-07: Rollback via CoreSink.
    #[test]
    fn rollback_via_sink() {
        let (engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());

        // AI draws two pixels.
        sink.submit(
            Actor::Ai("bot".into()),
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 0, y: 0 },
                color: Color::Rgba(50, 60, 70, 255),
            },
            None,
        )
        .unwrap();
        sink.submit(
            Actor::Ai("bot".into()),
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 1, y: 0 },
                color: Color::Rgba(80, 90, 100, 255),
            },
            None,
        )
        .unwrap();

        // Human draws a non-conflicting pixel.
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 7, y: 7 },
                color: Color::Rgba(1, 2, 3, 255),
            },
            None,
        )
        .unwrap();

        // Rollback AI (Safe) — should remove AI's two pixels.
        sink.rollback_actor(Actor::Ai("bot".into()), RollbackMode::Safe);

        let snap = engine.snapshot();
        assert_eq!(
            snap.get_pixels(0, 0, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 0, 0)]
        );
        assert_eq!(
            snap.get_pixels(1, 0, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 0, 0)]
        );
        // Human's pixel is untouched.
        assert_eq!(
            snap.get_pixels(7, 7, 1, 1).unwrap(),
            vec![Color::Rgba(1, 2, 3, 255)]
        );
    }

    // TC-ENG-08: Tags round-trip through add_frame_tag → DocRead::tags().
    #[test]
    fn tags_round_trip_through_read_api() {
        use drawkov_model::TagDirection;
        let (engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());
        // No tags yet.
        assert!(engine.snapshot().tags().is_empty(), "fresh doc has no tags");

        // Add a tag.
        sink.submit(
            Actor::Human,
            Command::AddFrameTag {
                name: "walk".into(),
                from_frame: 0,
                to_frame: 0,
                direction: TagDirection::Forward,
            },
            None,
        )
        .unwrap();

        let tags = engine.snapshot().tags();
        assert_eq!(tags.len(), 1, "one tag after add_frame_tag");
        assert_eq!(tags[0].name, "walk");
        assert_eq!(tags[0].from_frame, 0);
        assert_eq!(tags[0].to_frame, 0);
        assert!(matches!(tags[0].direction, TagDirection::Forward));
    }

    // TC-ENG-09: New RGBA document has empty palette; Indexed keeps default palette.
    #[test]
    fn new_rgba_doc_has_empty_palette() {
        let (engine, _sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());
        let palette = engine.snapshot().palette();
        assert!(
            palette.colors.is_empty(),
            "RGBA initial palette must be empty; got {} colors",
            palette.colors.len()
        );
    }

    // TC-ENG-10: New Indexed document retains the default palette.
    #[test]
    fn new_indexed_doc_has_default_palette() {
        let (engine, _sink, _rx) = start_engine_blank(8, 8, ColorMode::Indexed, None, settings());
        let palette = engine.snapshot().palette();
        assert!(
            !palette.colors.is_empty(),
            "Indexed initial palette must be non-empty"
        );
    }

    // TC-ENG-11: get_pixels_at on a non-active frame does not change active_frame.
    #[test]
    fn get_pixels_at_non_active_frame_does_not_change_active_frame() {
        let (engine, sink, _rx) = start_engine_blank(4, 4, ColorMode::Rgba, None, settings());
        // Add a second frame (the newly added frame becomes active).
        sink.submit(Actor::Human, Command::AddFrame { after: None }, None)
            .unwrap();

        // Draw a distinct pixel on each frame via frame-targeted writes.
        let c0 = Color::Rgba(10, 20, 30, 255);
        let c1 = Color::Rgba(40, 50, 60, 255);
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: Some(0),
                at: Coord { x: 0, y: 0 },
                color: c0,
            },
            None,
        )
        .unwrap();
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: Some(1),
                at: Coord { x: 0, y: 0 },
                color: c1,
            },
            None,
        )
        .unwrap();

        let snap = engine.snapshot();
        let active_before = snap.info().active_frame;

        // get_pixels_at addresses each frame independently of the active frame.
        assert_eq!(snap.get_pixels_at(Some(0), 0, 0, 1, 1).unwrap(), vec![c0]);
        assert_eq!(snap.get_pixels_at(Some(1), 0, 0, 1, 1).unwrap(), vec![c1]);

        // Reading a non-active frame must not change active_frame.
        let snap2 = engine.snapshot();
        assert_eq!(
            snap2.info().active_frame,
            active_before,
            "active_frame must be unchanged after get_pixels_at"
        );
    }

    // TC-ENG-UNDO-01: AI `undo` is actor-scoped — undoes the AI's own stroke,
    // even when a later human stroke sits on top.
    #[test]
    fn ai_undo_is_actor_scoped() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        let ai = Actor::Ai("bot".into());
        sink.submit(
            ai.clone(),
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 2, y: 2 },
                color: Color::Rgba(0, 0, 255, 255),
            },
            None,
        )
        .unwrap();
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 5, y: 5 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            None,
        )
        .unwrap();
        sink.submit(ai, Command::Undo, None).unwrap();
        let snap = engine.snapshot();
        assert_eq!(
            snap.get_pixels(2, 2, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 0, 0)],
            "AI stroke undone"
        );
        assert_eq!(
            snap.get_pixels(5, 5, 1, 1).unwrap(),
            vec![Color::Rgba(255, 0, 0, 255)],
            "human top stroke preserved"
        );
    }

    // TC-ENG-UNDO-02: Human `undo` stays global LIFO — undoes the top entry even
    // when it belongs to the AI.
    #[test]
    fn human_undo_is_global() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 5, y: 5 },
                color: Color::Rgba(255, 0, 0, 255),
            },
            None,
        )
        .unwrap();
        sink.submit(
            Actor::Ai("bot".into()),
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 2, y: 2 },
                color: Color::Rgba(0, 0, 255, 255),
            },
            None,
        )
        .unwrap();
        sink.submit(Actor::Human, Command::Undo, None).unwrap();
        let snap = engine.snapshot();
        assert_eq!(
            snap.get_pixels(2, 2, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 0, 0)],
            "top (AI) stroke undone by human global undo"
        );
        assert_eq!(
            snap.get_pixels(5, 5, 1, 1).unwrap(),
            vec![Color::Rgba(255, 0, 0, 255)],
        );
    }

    // TC-ENG-UNDO-03: `undo_command` (UndoEntry) surgically removes a specific
    // past stroke by id, restoring what was underneath and keeping later strokes.
    #[test]
    fn undo_command_removes_specific_stroke() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        let ai = Actor::Ai("bot".into());
        let first = sink
            .submit(
                ai.clone(),
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 2, y: 2 },
                    color: Color::Rgba(0, 0, 255, 255),
                },
                None,
            )
            .unwrap();
        sink.submit(
            ai.clone(),
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 7, y: 7 },
                color: Color::Rgba(0, 255, 0, 255),
            },
            None,
        )
        .unwrap();
        sink.submit(
            ai,
            Command::UndoEntry {
                id: first.history_id,
            },
            None,
        )
        .unwrap();
        let snap = engine.snapshot();
        assert_eq!(
            snap.get_pixels(2, 2, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 0, 0)],
            "first (non-top) stroke surgically removed"
        );
        assert_eq!(
            snap.get_pixels(7, 7, 1, 1).unwrap(),
            vec![Color::Rgba(0, 255, 0, 255)],
            "later stroke preserved"
        );
    }

    // TC-ENG-UNDO-04: `get_history` returns labeled, actor-filtered, newest-first
    // summaries via the applier query path.
    #[test]
    fn get_history_returns_labeled_summaries() {
        let (_engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        let ai = Actor::Ai("bot".into());
        sink.submit(
            ai.clone(),
            Command::DrawLine {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                from: Coord { x: 0, y: 0 },
                to: Coord { x: 3, y: 0 },
                color: Color::Rgba(1, 1, 1, 255),
            },
            None,
        )
        .unwrap();
        let last = sink
            .submit(
                ai.clone(),
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: None,
                    at: Coord { x: 5, y: 5 },
                    color: Color::Rgba(2, 2, 2, 255),
                },
                None,
            )
            .unwrap();
        // A human stroke must not appear in the AI-filtered history.
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: None,
                layer_name: None,
                frame: None,
                at: Coord { x: 8, y: 8 },
                color: Color::Rgba(3, 3, 3, 255),
            },
            None,
        )
        .unwrap();
        let hist = sink.history(Some(ai), 0, 10);
        assert_eq!(hist.len(), 2, "only the AI's two strokes");
        assert_eq!(hist[0].label, "draw_pixel");
        assert_eq!(hist[0].id, last.history_id.to_string());
        assert_eq!(hist[0].actor, "ai:bot");
        assert_eq!(hist[1].label, "draw_line");
    }

    // The DocSnapshot override of get_layer_pixels_at must read a SINGLE layer's
    // cel (not the composite) and reject out-of-bounds rects — proving the trait
    // default (which silently returns the composite) is genuinely overridden.
    #[test]
    fn docsnapshot_layer_scoped_read_isolates_layer_and_bounds_checks() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        // Second layer on top of the default one.
        sink.submit(
            Actor::Human,
            Command::NewLayer {
                name: Some("Top".into()),
                above: None,
            },
            None,
        )
        .unwrap();
        let layers = engine.snapshot().layers();
        assert_eq!(layers.len(), 2);
        let bottom_id = layers[0].id.to_string();
        let top_id = layers[1].id.to_string();

        // Red on the bottom layer, blue at the SAME coord on the top layer.
        let red = Color::Rgba(255, 0, 0, 255);
        let blue = Color::Rgba(0, 0, 255, 255);
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: Some(bottom_id.clone()),
                layer_name: None,
                frame: None,
                at: Coord { x: 4, y: 4 },
                color: red,
            },
            None,
        )
        .unwrap();
        sink.submit(
            Actor::Human,
            Command::DrawPixel {
                layer: None,
                layer_id: Some(top_id.clone()),
                layer_name: None,
                frame: None,
                at: Coord { x: 4, y: 4 },
                color: blue,
            },
            None,
        )
        .unwrap();

        let snap = engine.snapshot();
        // Composite sees the top (blue).
        let comp = snap.get_pixels_at(None, 4, 4, 1, 1).unwrap();
        assert_eq!(comp[0], blue, "composite shows the top layer");
        // Layer-scoped read of the bottom layer sees red, not the composite blue.
        let bottom = snap
            .get_layer_pixels_at(Some(&bottom_id), None, None, 4, 4, 1, 1)
            .unwrap();
        assert_eq!(bottom[0], red, "bottom layer read isolates its own pixel");
        // Top layer read sees blue.
        let top = snap
            .get_layer_pixels_at(Some(&top_id), None, None, 4, 4, 1, 1)
            .unwrap();
        assert_eq!(top[0], blue);
        // Out-of-bounds rect is rejected (never allocates unbounded).
        assert!(matches!(
            snap.get_layer_pixels_at(Some(&bottom_id), None, None, 0, 0, 100, 100),
            Err(CoreError::InvalidParams(_))
        ));
        // Unknown layer id → NotFound.
        assert!(matches!(
            snap.get_layer_pixels_at(
                Some("00000000-0000-0000-0000-000000000000"),
                None,
                None,
                0,
                0,
                1,
                1
            ),
            Err(CoreError::NotFound(_))
        ));
    }

    // A legacy Command carrying only a bare `layer` index (as a pre-migration
    // persisted macro would deserialize) is REJECTED at apply, not silently
    // retargeted to the active layer.
    #[test]
    fn legacy_layer_index_command_rejected_at_apply() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        sink.submit(
            Actor::Human,
            Command::NewLayer {
                name: Some("Top".into()),
                above: None,
            },
            None,
        )
        .unwrap();
        let before = engine.snapshot().layers().len();
        // Bare index target → rejected, no layer removed.
        let err = sink.submit(
            Actor::Human,
            Command::DeleteLayer {
                layer: Some(1),
                layer_id: None,
                layer_name: None,
            },
            None,
        );
        assert!(matches!(err, Err(CoreError::InvalidParams(_))));
        assert_eq!(
            engine.snapshot().layers().len(),
            before,
            "no layer deleted by a rejected legacy-index command"
        );
    }

    // TC-ENG-UNDO-05: surgical undo of a stroke is REJECTED (not a silent
    // no-op) when the same actor ran a structural command after it — replaying
    // the structural cel-snapshot would otherwise resurrect the stroke while
    // the tool reported success.
    #[test]
    fn surgical_undo_blocked_by_later_structural_command() {
        let (engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        let ai = Actor::Ai("bot".into());
        let first = sink
            .submit(
                ai.clone(),
                Command::DrawPixel {
                    layer: None,
                    layer_id: None,
                    layer_name: None,
                    frame: Some(0),
                    at: Coord { x: 3, y: 3 },
                    color: Color::Rgba(0, 0, 255, 255),
                },
                None,
            )
            .unwrap();
        // A later structural command by the same actor (appends a frame, which
        // also becomes the active frame).
        sink.submit(ai.clone(), Command::AddFrame { after: None }, None)
            .unwrap();
        // Surgically undoing the earlier pixel must fail loudly rather than
        // silently no-op and leave the stroke on screen.
        let result = sink.submit(
            ai,
            Command::UndoEntry {
                id: first.history_id,
            },
            None,
        );
        assert!(
            matches!(result, Err(CoreError::InvalidParams(_))),
            "expected InvalidParams, got {result:?}"
        );
        // The stroke is untouched on frame 0 after the rejected surgical undo.
        let snap = engine.snapshot();
        assert_eq!(
            snap.get_pixels_at(Some(0), 3, 3, 1, 1).unwrap(),
            vec![Color::Rgba(0, 0, 255, 255)],
            "stroke must remain after a rejected surgical undo"
        );
    }

    // TC-SEL-READ-01: CoreSink::selection() reflects the active selection and
    // clears with the selection. Exercises the full QuerySelection read path
    // (queue -> applier editor state -> reply) against a real engine.
    #[test]
    fn selection_read_round_trip() {
        let (_engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());

        // Nothing selected initially.
        assert!(sink.selection().is_none(), "fresh engine has no selection");

        // Select a 3x3 rect on layer 0: (1,1)..=(3,3) -> 9 pixels.
        sink.submit(
            Actor::Human,
            Command::SelectRegion {
                layer: None,
                layer_id: None,
                layer_name: None,
                from: Coord { x: 1, y: 1 },
                to: Coord { x: 3, y: 3 },
            },
            None,
        )
        .unwrap();
        let sel = sink
            .selection()
            .expect("selection active after select_region");
        assert_eq!(sel.layer, 0);
        assert_eq!(sel.pixel_count, 9);
        assert_eq!(sel.bounds, [1, 1, 3, 3]);

        // Clearing the selection reports none again.
        sink.submit(Actor::Human, Command::ClearSelection, None)
            .unwrap();
        assert!(
            sink.selection().is_none(),
            "selection must read as none after clear_selection"
        );
    }

    // TC-SEL-READ-02: new_document clears a stale selection (no masking carries
    // into the fresh document). Guards the "stale selection masks draws" fix.
    #[test]
    fn selection_read_cleared_by_new_document() {
        let (_engine, sink, _rx) = start_engine_blank(8, 8, ColorMode::Rgba, None, settings());
        sink.submit(
            Actor::Human,
            Command::SelectRegion {
                layer: None,
                layer_id: None,
                layer_name: None,
                from: Coord { x: 0, y: 0 },
                to: Coord { x: 2, y: 2 },
            },
            None,
        )
        .unwrap();
        assert!(sink.selection().is_some(), "precondition: selection set");

        sink.submit(
            Actor::Human,
            Command::NewDocument {
                width: 12,
                height: 12,
                mode: ColorMode::Rgba,
                palette: None,
            },
            None,
        )
        .unwrap();
        assert!(
            sink.selection().is_none(),
            "new_document must clear the selection so it cannot mask later draws"
        );
    }

    // TC-SEL-READ-03: selection_epoch in UpdateNotification advances only when a
    // command changed the selection — never for selection-neutral draws. This is
    // the gate the FE uses to avoid pulling the mask on the hot path.
    #[test]
    fn selection_epoch_advances_only_on_selection_change() {
        let (_engine, sink, rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());

        let draw = |x: u32, y: u32| Command::DrawPixel {
            layer: None,
            layer_id: None,
            layer_name: None,
            frame: None,
            at: Coord { x, y },
            color: Color::Rgba(1, 2, 3, 255),
        };

        sink.submit(Actor::Human, draw(1, 1), None).unwrap();
        assert_eq!(
            rx.recv().unwrap().selection_epoch,
            0,
            "draw_pixel must not bump the selection epoch"
        );

        sink.submit(
            Actor::Human,
            Command::SelectRegion {
                layer: None,
                layer_id: None,
                layer_name: None,
                from: Coord { x: 0, y: 0 },
                to: Coord { x: 2, y: 2 },
            },
            None,
        )
        .unwrap();
        assert_eq!(
            rx.recv().unwrap().selection_epoch,
            1,
            "select_region must bump the selection epoch"
        );

        sink.submit(Actor::Human, draw(0, 0), None).unwrap();
        assert_eq!(
            rx.recv().unwrap().selection_epoch,
            1,
            "a draw inside the selection must not bump the epoch"
        );

        sink.submit(Actor::Human, Command::ClearSelection, None)
            .unwrap();
        assert_eq!(
            rx.recv().unwrap().selection_epoch,
            2,
            "clear_selection must bump the selection epoch"
        );
    }

    // TC-SEL-READ-04: selection_mask (CoreSink) round-trips the full pixel set.
    #[test]
    fn selection_mask_round_trip() {
        let (_engine, sink, _rx) = start_engine_blank(16, 16, ColorMode::Rgba, None, settings());
        assert!(sink.selection_mask().is_none(), "no mask initially");

        // 2x3 rect: x in 1..=2, y in 1..=3 -> 6 pixels.
        sink.submit(
            Actor::Human,
            Command::SelectRegion {
                layer: None,
                layer_id: None,
                layer_name: None,
                from: Coord { x: 1, y: 1 },
                to: Coord { x: 2, y: 3 },
            },
            None,
        )
        .unwrap();
        let mask = sink.selection_mask().expect("mask after select_region");
        assert_eq!(mask.layer, 0);
        assert_eq!(mask.pixels.len(), 6);
        let set: std::collections::HashSet<(u32, u32)> =
            mask.pixels.iter().map(|c| (c.x, c.y)).collect();
        for y in 1..=3 {
            for x in 1..=2 {
                assert!(set.contains(&(x, y)), "mask must contain ({x},{y})");
            }
        }

        sink.submit(Actor::Human, Command::ClearSelection, None)
            .unwrap();
        assert!(
            sink.selection_mask().is_none(),
            "mask must read None after clear_selection"
        );
    }
}
