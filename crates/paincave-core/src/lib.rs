//! Pure-Rust, WASM-compatible shared domain core for PainCave.

#[cfg(feature = "full")]
pub mod crypto;
pub mod fit;
#[cfg(feature = "full")]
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

#[cfg(feature = "full")]
pub use crypto::*;
pub use fit::*;
#[cfg(feature = "full")]
pub use import::*;
pub use physiology::*;
pub use protocol::*;
pub use routes::*;
pub use workout::*;
