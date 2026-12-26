//! Text fields used when preparing a manual control profile.

mod joy_scan;
mod load;
mod tokens;

pub use joy_scan::joystick_scan_cdb0;
pub use load::{ManualProfileError, ManualProfileTable};

pub use tokens::{
    keyboard_scan_c280, manual_command_d7b0, manual_device_class_c130, manual_option_d600,
};
