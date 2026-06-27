//! Shared application state for the Drawkov Tauri app.
//!
//! `AppState` is the single Tauri-managed state struct.  It holds:
//! - A swappable engine handle (`ArcSwap<EngineHandles>`) so open/new
//!   operations can atomically replace the current engine without rewiring
//!   the long-lived `Arc<dyn CommandSink>` / `Arc<dyn DocRead>` that are
//!   already injected into the MCP server.
//! - The `Db` (persistence), `Settings`, `ConsentStore`, `RateLimiter`,
//!   and the MCP server task handle.
//! - The bearer token shared with the MCP layer.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use arc_swap::ArcSwap;
use parking_lot::{Mutex, RwLock};

use drawkov_core::{start_engine_blank, CoreSink, Engine, UpdateNotification};
use drawkov_model::{
    Actor, Color, ColorMode, Command, CommandSink, CoreError, DocInfo, DocRead, Document,
    FrameInfo, LayerInfo, PaletteInfo, Receipt, Revision, Settings,
};
use drawkov_persistence::Db;
use drawkov_security::{generate_token, ConsentStore, RateLimiter, Token};

// ─── EngineHandles ────────────────────────────────────────────────────────────

/// Live engine state placed behind `ArcSwap` so it can be atomically replaced
/// when the user opens a new document or creates a blank one.
///
/// The `Receiver<UpdateNotification>` is NOT stored here; it is consumed by the
/// update-watcher task managed separately in `AppState`.
pub struct EngineHandles {
    pub engine: Engine,
    pub sink: CoreSink,
}

// ─── AppCommandSink ───────────────────────────────────────────────────────────

/// A stable `Arc<dyn CommandSink>` that forwards through the current engine.
///
/// Safe to give to MCP or macros: when the engine is swapped the next `submit`
/// call will hit the new engine automatically.
pub struct AppCommandSink(pub Arc<ArcSwap<EngineHandles>>);

impl CommandSink for AppCommandSink {
    fn submit(
        &self,
        actor: Actor,
        cmd: Command,
        expected_revision: Option<Revision>,
    ) -> Result<Receipt, CoreError> {
        self.0.load().sink.submit(actor, cmd, expected_revision)
    }
}

// ─── AppDocRead ───────────────────────────────────────────────────────────────

/// A stable `Arc<dyn DocRead>` that takes a fresh snapshot on every call.
///
/// The `document()` method panics — it is for compositor/exporter use only.
/// For export operations take `engine_handles.load().engine.snapshot()` at
/// the call site.
pub struct AppDocRead(pub Arc<ArcSwap<EngineHandles>>);

impl DocRead for AppDocRead {
    fn info(&self) -> DocInfo {
        self.0.load().engine.snapshot().info()
    }

    fn revision(&self) -> Revision {
        self.0.load().engine.revision_arc().load(Ordering::Relaxed)
    }

    fn layers(&self) -> Vec<LayerInfo> {
        self.0.load().engine.snapshot().layers()
    }

    fn frames(&self) -> Vec<FrameInfo> {
        self.0.load().engine.snapshot().frames()
    }

    fn palette(&self) -> PaletteInfo {
        self.0.load().engine.snapshot().palette()
    }

    fn get_pixels(&self, x: u32, y: u32, w: u32, h: u32) -> Result<Vec<Color>, CoreError> {
        self.0.load().engine.snapshot().get_pixels(x, y, w, h)
    }

    /// **Not available through the swappable MCP handle.**
    ///
    /// For compositor/exporter use, take `engine_handles.load().engine.snapshot()`
    /// at the call site; `DocSnapshot` implements `DocRead` with a full `document()`.
    fn document(&self) -> &Document {
        unimplemented!(
            "document() is compositor/exporter-only; \
             call engine_handles.load().engine.snapshot() at the call site"
        )
    }

    /// Owned snapshot of the live document via the engine snapshot.
    ///
    /// `Engine::snapshot()` returns a `DocSnapshot` backed by an owned clone
    /// whose `document()` is valid, so this avoids the panicking `document()`.
    fn document_owned(&self) -> Document {
        self.0.load().engine.snapshot().document().clone()
    }
}

// ─── McpServerHandle ─────────────────────────────────────────────────────────

/// A running MCP server instance.
pub struct McpServerHandle {
    pub port: u16,
    /// URL-safe base64 bearer token — presented to the UI once on enable.
    pub token_encoded: String,
    pub abort: tokio::task::AbortHandle,
}

// ─── AppState ────────────────────────────────────────────────────────────────

/// The single Tauri-managed state struct.
pub struct AppState {
    /// Swappable engine: replace atomically on new/open without rewiring MCP.
    pub engine_handles: Arc<ArcSwap<EngineHandles>>,

    /// Stable command sink shared with MCP and macro playback.
    pub app_sink: Arc<AppCommandSink>,

    /// Stable read handle shared with MCP resources / tools.
    pub app_doc: Arc<AppDocRead>,

    /// SQLite persistence (settings, recent, macros, audit).
    pub db: Arc<Db>,

    /// Current settings (loaded at startup; updated via CMD_SETTINGS_SET).
    pub settings: Arc<RwLock<Settings>>,

    /// Per-client consent registry (shared with the MCP guard).
    pub consent: Arc<ConsentStore>,

    /// Per-client rate limiter (shared with the MCP guard).
    pub rate: Arc<RateLimiter>,

    /// Active bearer token shared with the MCP guard.
    pub token: Arc<RwLock<Token>>,

    /// Last saved / opened document path (`None` = unsaved new document).
    pub current_path: Arc<RwLock<Option<PathBuf>>>,

    /// Running MCP server task, if enabled.
    pub mcp_state: Arc<Mutex<Option<McpServerHandle>>>,

    /// Abort handle for the current update-watcher task.
    pub update_watcher: Arc<Mutex<Option<tokio::task::AbortHandle>>>,

    /// Path to the crash-recovery slot (`<app_data>/recovery.drawkov`).
    pub recovery_path: PathBuf,

    /// Active macro recorder.  `None` = not recording.
    pub recorder: Arc<Mutex<Option<drawkov_macros::record::Recorder>>>,
}

// ─── Factory ─────────────────────────────────────────────────────────────────

/// Construct the initial `AppState` with a blank 64×64 document.
///
/// Returns `(AppState, Receiver<UpdateNotification>)`.  Pass the receiver to
/// `spawn_update_watcher` immediately so update notifications are not dropped.
pub fn init_app_state(
    db: Arc<Db>,
    settings: Settings,
    recovery_path: PathBuf,
) -> (AppState, Receiver<UpdateNotification>) {
    let (engine, sink, updates) =
        start_engine_blank(64, 64, ColorMode::Rgba, None, settings.history_limit);
    let handles = Arc::new(ArcSwap::new(Arc::new(EngineHandles { engine, sink })));
    let app_sink = Arc::new(AppCommandSink(Arc::clone(&handles)));
    let app_doc = Arc::new(AppDocRead(Arc::clone(&handles)));
    let token = generate_token().expect("OS entropy available at startup");

    let state = AppState {
        engine_handles: handles,
        app_sink,
        app_doc,
        db,
        settings: Arc::new(RwLock::new(settings)),
        consent: Arc::new(ConsentStore::new()),
        rate: Arc::new(RateLimiter::new()),
        token: Arc::new(RwLock::new(token)),
        current_path: Arc::new(RwLock::new(None)),
        mcp_state: Arc::new(Mutex::new(None)),
        update_watcher: Arc::new(Mutex::new(None)),
        recovery_path,
        recorder: Arc::new(Mutex::new(None)),
    };

    (state, updates)
}

/// Atomically replace the engine handles.
///
/// After this call the stable `app_sink` and `app_doc` see the new engine.
/// The caller must simultaneously abort the old update-watcher task and spawn
/// a new one with the `Receiver<UpdateNotification>` from `start_engine*`.
pub fn swap_engine_handles(state: &AppState, engine: Engine, sink: CoreSink) {
    state
        .engine_handles
        .store(Arc::new(EngineHandles { engine, sink }));
}
