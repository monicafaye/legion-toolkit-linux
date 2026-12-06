pub mod automation;
pub mod backend;
pub mod error;
pub mod ipc;
pub mod model;
pub mod sensors;
pub mod sysfs;

pub use backend::LegionBackend;
pub use error::{LegionError, Result};
pub use ipc::IpcClient;
pub use model::*;
pub use sysfs::Sysfs;
