//! MCP resource handlers (M-08, M-09, M-14).
//!
//! Resources:
//! - `canvas://grid`        — text grid of the active frame (windowed).
//! - `canvas://preview.png` — PNG composite of the active frame.
//! - `canvas://layers`      — layer metadata JSON.
//! - `canvas://frames`      — frame metadata JSON.
//! - `canvas://palette`     — palette metadata JSON.
//!
//! Every response embeds the current `revision` in `_meta`.

use base64::Engine as _;
use drawkov_render::{grid_text, preview_png, GridWindow};
use rmcp::model::{
    AnnotateAble, ListResourcesResult, Meta, RawResource, ReadResourceResult, Resource,
    ResourceContents,
};

use crate::server::DrawkovMcp;

// ─── Static resource list ─────────────────────────────────────────────────────

pub fn list_resources() -> ListResourcesResult {
    let resources: Vec<Resource> = vec![
        RawResource::new("canvas://grid", "Canvas Grid")
            .with_title("Text grid of the active frame")
            .with_description(
                "ASCII/Unicode character grid showing the composited active frame.  \
                 Always covers the full canvas; downsampled to at most 64×64 cells when larger.",
            )
            .with_mime_type("text/plain")
            .no_annotation(),
        RawResource::new("canvas://preview.png", "Preview PNG")
            .with_title("PNG composite of the active frame")
            .with_description(
                "Full-resolution PNG of the composited active frame (base64-encoded blob).",
            )
            .with_mime_type("image/png")
            .no_annotation(),
        RawResource::new("canvas://layers", "Layers")
            .with_title("Layer metadata")
            .with_description("JSON array of LayerInfo snapshots.")
            .with_mime_type("application/json")
            .no_annotation(),
        RawResource::new("canvas://frames", "Frames")
            .with_title("Frame metadata")
            .with_description("JSON array of FrameInfo snapshots.")
            .with_mime_type("application/json")
            .no_annotation(),
        RawResource::new("canvas://palette", "Palette")
            .with_title("Palette metadata")
            .with_description("JSON PaletteInfo snapshot.")
            .with_mime_type("application/json")
            .no_annotation(),
    ];

    ListResourcesResult {
        resources,
        meta: None,
        next_cursor: None,
    }
}

// ─── Read dispatch ────────────────────────────────────────────────────────────

pub fn read_resource(
    state: &DrawkovMcp,
    uri: &str,
    client_id: &str,
) -> Result<ReadResourceResult, rmcp::ErrorData> {
    state.audit_resource(client_id, uri);
    match uri {
        "canvas://grid" => read_grid(state),
        "canvas://preview.png" => read_preview(state),
        "canvas://layers" => read_layers(state),
        "canvas://frames" => read_frames(state),
        "canvas://palette" => read_palette(state),
        _ => Err(rmcp::ErrorData::new(
            rmcp::model::ErrorCode(-32006),
            format!("unknown resource URI: {uri}"),
            None,
        )),
    }
}

// ─── Individual resource readers ─────────────────────────────────────────────

fn read_grid(state: &DrawkovMcp) -> Result<ReadResourceResult, rmcp::ErrorData> {
    // Always span the full canvas; the grid renderer downsamples if needed.
    let doc = state.doc.document_owned();
    let win = GridWindow {
        x: 0,
        y: 0,
        w: doc.width,
        h: doc.height,
    };
    let revision = state.doc.revision();
    let text = grid_text(&doc, revision, win);
    let meta = revision_meta(revision);
    let contents = vec![ResourceContents::TextResourceContents {
        uri: "canvas://grid".into(),
        mime_type: Some("text/plain".into()),
        text,
        meta: Some(meta),
    }];
    Ok(ReadResourceResult::new(contents))
}

fn read_preview(state: &DrawkovMcp) -> Result<ReadResourceResult, rmcp::ErrorData> {
    let doc = state.doc.document_owned();
    let revision = state.doc.revision();
    let png_bytes = preview_png(&doc, doc.active_frame);
    let blob = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    let meta = revision_meta(revision);
    let contents = vec![ResourceContents::BlobResourceContents {
        uri: "canvas://preview.png".into(),
        mime_type: Some("image/png".into()),
        blob,
        meta: Some(meta),
    }];
    Ok(ReadResourceResult::new(contents))
}

fn read_layers(state: &DrawkovMcp) -> Result<ReadResourceResult, rmcp::ErrorData> {
    let revision = state.doc.revision();
    let layers = state.doc.layers();
    let json_text = serde_json::json!({ "revision": revision, "layers": layers }).to_string();
    let meta = revision_meta(revision);
    let contents = vec![ResourceContents::TextResourceContents {
        uri: "canvas://layers".into(),
        mime_type: Some("application/json".into()),
        text: json_text,
        meta: Some(meta),
    }];
    Ok(ReadResourceResult::new(contents))
}

fn read_frames(state: &DrawkovMcp) -> Result<ReadResourceResult, rmcp::ErrorData> {
    let revision = state.doc.revision();
    let frames = state.doc.frames();
    let tags = state.doc.tags();
    let json_text =
        serde_json::json!({ "revision": revision, "frames": frames, "tags": tags }).to_string();
    let meta = revision_meta(revision);
    let contents = vec![ResourceContents::TextResourceContents {
        uri: "canvas://frames".into(),
        mime_type: Some("application/json".into()),
        text: json_text,
        meta: Some(meta),
    }];
    Ok(ReadResourceResult::new(contents))
}

fn read_palette(state: &DrawkovMcp) -> Result<ReadResourceResult, rmcp::ErrorData> {
    let revision = state.doc.revision();
    let palette = state.doc.palette();
    let json_text = serde_json::json!({ "revision": revision, "palette": palette }).to_string();
    let meta = revision_meta(revision);
    let contents = vec![ResourceContents::TextResourceContents {
        uri: "canvas://palette".into(),
        mime_type: Some("application/json".into()),
        text: json_text,
        meta: Some(meta),
    }];
    Ok(ReadResourceResult::new(contents))
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn revision_meta(revision: u64) -> Meta {
    use rmcp::model::object;
    Meta(object(serde_json::json!({ "_revision": revision })))
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use drawkov_model::{
        AuditEntry, BlendMode, Cel, Color, ColorMode, CoreError, DocInfo, DocRead, Document, Frame,
        FrameInfo, Layer, LayerInfo, Palette, PaletteInfo, PixelBuffer, Revision,
    };
    use std::sync::Arc;
    use uuid::Uuid;

    struct FixedDoc {
        rev: Revision,
        doc: Document,
    }

    impl DocRead for FixedDoc {
        fn info(&self) -> DocInfo {
            DocInfo {
                id: "test-id".into(),
                name: "test".into(),
                width: 8,
                height: 8,
                color_mode: ColorMode::Rgba,
                active_frame: 0,
                active_layer: 0,
                layer_count: 1,
                frame_count: 1,
                revision: self.rev,
            }
        }
        fn revision(&self) -> Revision {
            self.rev
        }
        fn layers(&self) -> Vec<LayerInfo> {
            vec![]
        }
        fn frames(&self) -> Vec<FrameInfo> {
            vec![]
        }
        fn palette(&self) -> PaletteInfo {
            PaletteInfo {
                id: Uuid::new_v4().to_string(),
                name: "".into(),
                indexed: false,
                colors: vec![],
            }
        }
        fn tags(&self) -> Vec<drawkov_model::TagInfo> {
            vec![]
        }
        fn get_pixels_at(
            &self,
            _frame: Option<usize>,
            _x: u32,
            _y: u32,
            _w: u32,
            _h: u32,
        ) -> Result<Vec<Color>, CoreError> {
            Ok(vec![])
        }
        fn get_pixels(&self, _x: u32, _y: u32, _w: u32, _h: u32) -> Result<Vec<Color>, CoreError> {
            Ok(vec![])
        }
        fn document_owned(&self) -> drawkov_model::Document {
            self.doc.clone()
        }
    }

    struct NullAudit;
    impl drawkov_model::AuditSink for NullAudit {
        fn record(&self, _entry: AuditEntry) {}
    }

    struct NullSink;
    impl drawkov_model::CommandSink for NullSink {
        fn submit(
            &self,
            _: drawkov_model::Actor,
            _: drawkov_model::Command,
            _: Option<Revision>,
        ) -> Result<drawkov_model::Receipt, CoreError> {
            Err(CoreError::NotFound("null sink".into()))
        }
    }

    struct NullHistory;
    impl drawkov_model::HistoryRead for NullHistory {
        fn history(
            &self,
            _: Option<drawkov_model::Actor>,
            _: usize,
            _: usize,
        ) -> Vec<drawkov_model::HistorySummary> {
            Vec::new()
        }
    }

    struct NullSelection;
    impl drawkov_model::SelectionRead for NullSelection {
        fn selection(&self) -> Option<drawkov_model::SelectionInfo> {
            None
        }
        fn selection_mask(&self) -> Option<drawkov_model::SelectionMask> {
            None
        }
    }

    fn tiny_doc() -> Document {
        let layer_id = Uuid::new_v4();
        let frame_id = Uuid::new_v4();
        let mut buf = PixelBuffer::new(8, 8);
        buf.set(0, 0, [255, 0, 0, 255]);
        Document {
            id: Uuid::new_v4(),
            name: "test".into(),
            width: 8,
            height: 8,
            color_mode: ColorMode::Rgba,
            active_frame: 0,
            active_layer: 0,
            layers: vec![Layer {
                id: layer_id,
                z_order: 0,
                name: "L".into(),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
                visible: true,
                locked: false,
                group_id: None,
            }],
            frames: vec![Frame {
                id: frame_id,
                index: 0,
                duration_ms: 100,
            }],
            tags: vec![],
            cels: vec![Cel {
                id: Uuid::new_v4(),
                frame_id,
                layer_id,
                linked_cel_id: None,
                buffer: buf,
            }],
            palette: Palette {
                id: Uuid::new_v4(),
                name: "p".into(),
                indexed: false,
                colors: vec![],
            },
        }
    }

    fn make_state(rev: Revision) -> DrawkovMcp {
        let token = drawkov_security::generate_token().expect("token");
        DrawkovMcp::new(
            Arc::new(NullSink),
            Arc::new(FixedDoc {
                rev,
                doc: tiny_doc(),
            }),
            Arc::new(NullHistory),
            Arc::new(NullSelection),
            Arc::new(NullAudit),
            Arc::new(drawkov_security::ConsentStore::new()),
            Arc::new(drawkov_security::RateLimiter::new()),
            Arc::new(parking_lot::RwLock::new(token)),
        )
    }

    #[test]
    fn list_resources_returns_five_entries() {
        let result = list_resources();
        assert_eq!(result.resources.len(), 5);
        let uris: Vec<&str> = result.resources.iter().map(|r| r.uri.as_str()).collect();
        assert!(uris.contains(&"canvas://grid"));
        assert!(uris.contains(&"canvas://preview.png"));
        assert!(uris.contains(&"canvas://layers"));
        assert!(uris.contains(&"canvas://frames"));
        assert!(uris.contains(&"canvas://palette"));
    }

    #[test]
    fn read_layers_embeds_revision() {
        let state = make_state(42);
        let result = read_resource(&state, "canvas://layers", "test-client").unwrap();
        match &result.contents[0] {
            ResourceContents::TextResourceContents {
                text,
                meta: Some(_),
                ..
            } => {
                let v: serde_json::Value = serde_json::from_str(text).unwrap();
                assert_eq!(v["revision"].as_u64(), Some(42));
            }
            _ => panic!("unexpected content type"),
        }
    }

    #[test]
    fn read_frames_embeds_revision() {
        let state = make_state(7);
        let result = read_resource(&state, "canvas://frames", "test-client").unwrap();
        match &result.contents[0] {
            ResourceContents::TextResourceContents { text, .. } => {
                let v: serde_json::Value = serde_json::from_str(text).unwrap();
                assert_eq!(v["revision"].as_u64(), Some(7));
            }
            _ => panic!("unexpected"),
        }
    }

    #[test]
    fn read_palette_embeds_revision() {
        let state = make_state(99);
        let result = read_resource(&state, "canvas://palette", "test-client").unwrap();
        match &result.contents[0] {
            ResourceContents::TextResourceContents { text, .. } => {
                let v: serde_json::Value = serde_json::from_str(text).unwrap();
                assert_eq!(v["revision"].as_u64(), Some(99));
            }
            _ => panic!("unexpected"),
        }
    }

    #[test]
    fn unknown_resource_uri_gives_not_found_code() {
        let state = make_state(0);
        let err = read_resource(&state, "canvas://nope", "t").unwrap_err();
        assert_eq!(err.code.0, -32006);
    }

    #[test]
    fn all_resource_reads_succeed() {
        // grid and preview composite through document_owned(); none should panic.
        let state = make_state(1);
        let grid = read_resource(&state, "canvas://grid", "t").expect("grid reads");
        match &grid.contents[0] {
            ResourceContents::TextResourceContents { text, .. } => {
                assert!(text.contains("rev="), "grid text embeds the revision");
            }
            _ => panic!("grid must be text content"),
        }
        let preview = read_resource(&state, "canvas://preview.png", "t").expect("preview reads");
        match &preview.contents[0] {
            ResourceContents::BlobResourceContents { blob, .. } => {
                assert!(!blob.is_empty(), "preview emits a PNG blob");
            }
            _ => panic!("preview must be blob content"),
        }
        let _ = read_resource(&state, "canvas://layers", "t");
        let _ = read_resource(&state, "canvas://frames", "t");
        let _ = read_resource(&state, "canvas://palette", "t");
    }
}
