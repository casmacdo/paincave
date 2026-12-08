//! Pure-Rust, WASM-compatible shared domain core for PainCave.

pub mod crypto;
pub mod fit;
pub mod import;
pub mod physiology;
pub mod protocol;
pub mod routes;
pub mod workout;

pub const PAINCAVE_SCHEMA_VERSION: u32 = 1;

#[cfg(feature = "codegen")]
pub use schemars;
#[cfg(feature = "codegen")]
pub use ts_rs;

pub use crypto::*;
pub use fit::*;
pub use import::*;
pub use physiology::*;
pub use protocol::*;
pub use routes::*;
pub use workout::*;
