//! What is the device's own. Most of it is in `pplay_base`.

use std::pin::Pin;

mod device;
mod kept_file;
mod lane;

pub use device::Device;
pub use kept_file::KeptFile;
pub use lane::Lane;

/// Something outside that is asked and answers later. On the window's thread.
pub type Later<Answer> = Pin<Box<dyn Future<Output = Answer>>>;
