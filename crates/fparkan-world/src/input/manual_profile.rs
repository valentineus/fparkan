//! Text fields used when preparing a manual control profile.

mod cache;
mod joy_scan;
mod load;
mod tokens;

pub use cache::{
    bind_manual_profile_b3e0, manual_profile_frame_f100, prepare_manual_profile_f100,
    ManualProfileCache, ManualProfileCommandHost, ManualProfileFrame, ManualProfileFrameError,
};
pub use joy_scan::joystick_scan_cdb0;
pub use load::{
    dispatch_manual_rows_f100, ManualProfileDispatchContext, ManualProfileDispatchError,
    ManualProfileError, ManualProfileTable,
};

pub use tokens::{
    keyboard_scan_c280, manual_command_d7b0, manual_device_class_c130, manual_option_d600,
};
