mod engine;
mod error;
mod store;

pub use engine::{init, platform_dir};
pub use error::CoreError;
pub use store::{DocId, DocInfo, DocStore, PageSize};
