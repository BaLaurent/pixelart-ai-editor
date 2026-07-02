//! MCP tool implementations, split by domain.
//!
//! Each sub-module defines a `#[tool_router(router = <name>)]` impl block on
//! [`DrawkovMcp`] and an associated extension marker trait (used only to bring
//! the generated constructor into scope in `DrawkovMcp::new`).

pub mod anim;
pub mod brush;
pub mod coords;
pub mod draw;
pub mod export;
pub mod font;
pub mod macro_tools;
pub mod palette;
pub mod selection;
pub mod structure;
