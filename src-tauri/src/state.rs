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
    FrameInfo, HistoryRead, HistorySummary, LayerInfo, PaletteInfo, Receipt, Revision,
    SelectionInfo, SelectionMask, SelectionRead, Settings,
};
use drawkov_persistence::Db;
use drawkov_security::{generate_token, is_valid_token, ConsentStore, RateLimiter, Token};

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
/// `document_owned()` takes a fresh engine snapshot on each call; there is no
/// borrowing `document()` accessor, since the live engine is lock-guarded.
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

    fn get_pixels_at(
        &self,
        frame: Option<usize>,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
    ) -> Result<Vec<Color>, CoreError> {
        self.0
            .load()
            .engine
            .snapshot()
            .get_pixels_at(frame, x, y, w, h)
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
        self.0
            .load()
            .engine
            .snapshot()
            .get_layer_pixels_at(layer_id, layer_name, frame, x, y, w, h)
    }

    /// Owned snapshot of the live document via the engine snapshot.
    ///
    /// `Engine::snapshot()` returns a `DocSnapshot` backed by an owned clone,
    /// so this is a cheap clone of an already-isolated document.
    fn document_owned(&self) -> Document {
        self.0.load().engine.snapshot().document().clone()
    }
}

// ─── AppHistoryRead ─────────────────────────────────────────────────────────

/// A stable `Arc<dyn HistoryRead>` that forwards through the current engine's
/// sink, so the MCP `get_history` tool keeps working across engine swaps.
pub struct AppHistoryRead(pub Arc<ArcSwap<EngineHandles>>);

impl HistoryRead for AppHistoryRead {
    fn history(&self, actor: Option<Actor>, offset: usize, limit: usize) -> Vec<HistorySummary> {
        self.0.load().sink.history(actor, offset, limit)
    }
}

// ─── AppSelectionRead ─────────────────────────────────────────────────────────

/// A stable `Arc<dyn SelectionRead>` that forwards through the current engine's
/// sink, so the MCP `get_selection` tool and selection-aware mutator feedback
/// keep working across engine swaps.
pub struct AppSelectionRead(pub Arc<ArcSwap<EngineHandles>>);

impl SelectionRead for AppSelectionRead {
    fn selection(&self) -> Option<SelectionInfo> {
        self.0.load().sink.selection()
    }

    fn selection_mask(&self) -> Option<SelectionMask> {
        self.0.load().sink.selection_mask()
    }
}

// ─── McpServerHandle ─────────────────────────────────────────────────────────

/// A running MCP server instance.
pub struct McpServerHandle {
    pub port: u16,
    /// URL-safe base64 bearer token — presented to the UI once on enable.
    pub token_encoded: String,
    pub abort: tauri::async_runtime::JoinHandle<()>,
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

    /// Stable read handle over the undo history shared with MCP (`get_history`).
    pub app_history: Arc<AppHistoryRead>,

    /// Stable read handle over the active selection shared with MCP
    /// (`get_selection` + selection-aware mutator feedback).
    pub app_selection: Arc<AppSelectionRead>,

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
    pub update_watcher: Arc<Mutex<Option<tauri::async_runtime::JoinHandle<()>>>>,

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
    let app_history = Arc::new(AppHistoryRead(Arc::clone(&handles)));
    let app_selection = Arc::new(AppSelectionRead(Arc::clone(&handles)));
    let token = load_or_create_token(&db);

    let state = AppState {
        engine_handles: handles,
        app_sink,
        app_doc,
        app_history,
        app_selection,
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

/// Persistence key for the stable MCP bearer token in the settings KV store.
pub(crate) const MCP_TOKEN_KEY: &str = "mcp_token";

/// Load the persisted MCP bearer token, or generate and persist a fresh one.
///
/// The token is intentionally long-lived: a local MCP server gains nothing from
/// rotating it on every launch, and a stable token keeps the operator's client
/// configuration valid across restarts. A stored value is reused only if it
/// still passes [`is_valid_token`]; otherwise (absent or corrupt) a fresh token
/// is generated and saved.
fn load_or_create_token(db: &Db) -> Token {
    if let Ok(Some(stored)) = db.settings_get(MCP_TOKEN_KEY) {
        if is_valid_token(&stored) {
            return Token::from_string(stored);
        }
    }
    let token = generate_token().expect("OS entropy available at startup");
    // Best-effort persistence: a failure here is non-fatal (the in-memory token
    // still works this session); the next launch simply regenerates.
    let _ = db.settings_set(MCP_TOKEN_KEY, token.encoded());
    token
}

/// Persistence key for the operator's desired MCP-server state in the settings
/// KV store. Stored as `"true"` / `"false"`.
pub(crate) const MCP_ENABLED_KEY: &str = "mcp_enabled";

/// Load the persisted "MCP server enabled" flag.
///
/// Defaults to `false` when absent or unparseable: a fresh install starts with
/// the server off until the operator explicitly enables it. Once enabled, the
/// choice is remembered so the server comes back up on the next launch instead
/// of resetting to off every restart.
pub(crate) fn load_mcp_enabled(db: &Db) -> bool {
    matches!(db.settings_get(MCP_ENABLED_KEY), Ok(Some(v)) if v == "true")
}

/// Persist the operator's desired MCP-server state (best-effort).
///
/// A failure here is non-fatal: the server still reflects the request this
/// session; only the across-restart memory is lost.
pub(crate) fn store_mcp_enabled(db: &Db, enabled: bool) {
    let _ = db.settings_set(MCP_ENABLED_KEY, if enabled { "true" } else { "false" });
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

#[cfg(test)]
mod token_persistence_tests {
    use super::*;

    fn mem_db() -> Db {
        Db::open(":memory:").expect("open in-memory db")
    }

    #[test]
    fn token_is_generated_persisted_and_reused() {
        let db = mem_db();
        // First launch: nothing stored → generate and persist.
        let first = load_or_create_token(&db).encoded().to_owned();
        assert!(is_valid_token(&first));
        // Simulated restart: same Db → identical token (stable across launches).
        let second = load_or_create_token(&db).encoded().to_owned();
        assert_eq!(first, second, "token must be stable across launches");
    }

    #[test]
    fn corrupt_stored_token_is_regenerated_and_persisted() {
        let db = mem_db();
        db.settings_set(MCP_TOKEN_KEY, "short")
            .expect("seed invalid token");
        let token = load_or_create_token(&db);
        assert!(
            is_valid_token(token.encoded()),
            "an invalid stored token must be replaced with a valid one"
        );
        let stored = db.settings_get(MCP_TOKEN_KEY).unwrap().unwrap();
        assert_eq!(stored, token.encoded(), "the replacement must be persisted");
    }

    #[test]
    fn mcp_enabled_defaults_to_false_when_absent() {
        let db = mem_db();
        assert!(
            !load_mcp_enabled(&db),
            "a fresh install must start with the MCP server off"
        );
    }

    #[test]
    fn mcp_enabled_round_trips_across_launches() {
        let db = mem_db();
        store_mcp_enabled(&db, true);
        assert!(
            load_mcp_enabled(&db),
            "an enabled server must be remembered across restarts"
        );
        store_mcp_enabled(&db, false);
        assert!(
            !load_mcp_enabled(&db),
            "disabling must also persist, not just enabling"
        );
    }

    #[test]
    fn mcp_enabled_treats_garbage_as_disabled() {
        let db = mem_db();
        db.settings_set(MCP_ENABLED_KEY, "yes").expect("seed");
        assert!(
            !load_mcp_enabled(&db),
            "only the literal \"true\" enables; anything else is off"
        );
    }
}
