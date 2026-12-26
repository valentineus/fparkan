//! Control.dll queues for detached-part motion and damage records.

pub mod damage;
pub mod queue;
pub use queue::{impulse, resize};
