//! Unified error type for the interop crate.

/// Errors produced by the format importers/exporters.
#[derive(Debug, thiserror::Error)]
pub enum InteropError {
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),

    #[error("ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("image codec: {0}")]
    Image(#[from] image::ImageError),

    #[error("XML: {0}")]
    Xml(String),

    #[error("aseprite parse: {0}")]
    AsepriteRead(String),

    #[error("format: {0}")]
    Format(String),
}

impl From<quick_xml::Error> for InteropError {
    fn from(e: quick_xml::Error) -> Self {
        Self::Xml(e.to_string())
    }
}

impl From<quick_xml::events::attributes::AttrError> for InteropError {
    fn from(e: quick_xml::events::attributes::AttrError) -> Self {
        Self::Xml(e.to_string())
    }
}

impl From<asefile::AsepriteParseError> for InteropError {
    fn from(e: asefile::AsepriteParseError) -> Self {
        Self::AsepriteRead(e.to_string())
    }
}
