//! Control.dll tag 4 camera state, registration and mode commands.

use crate::{control::camera_motion::CameraMotion, X87Stack};

/// The wrapper at +0x38 and the queried camera at +0xd8 are different objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraWrapper(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraInterface(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraScene(pub u32);

/// Tag 4's additional state. The common +0x50 and +0x34 words and the
/// coefficient block remain in the device owner and are borrowed for calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraReceiver {
    pub phase: [u32; 3], // +0x94, +0x98, +0x9c
    pub ready: u8,       // +0x2c
    pub motion: CameraMotion,
    pub wrapper: Option<CameraWrapper>,
    pub interface: Option<CameraInterface>,
}

impl Default for CameraReceiver {
    fn default() -> Self {
        Self {
            phase: [0x3f00_0000; 3],
            ready: 1,
            motion: CameraMotion {
                time_origin: 0,
                power: 0x4040_0000,
                frequency: 0x4040_0000,
                transition_seconds: 0x4020_0000,
                target: [0; 3],
                offset: [0; 3],
                previous: [0; 3],
                transitioning: 1,
            },
            wrapper: None,
            interface: None,
        }
    }
}

/// Shared device and arithmetic state, also visible to callbacks on reentry.
pub struct CameraReceiverContext<'a> {
    pub receiver: &'a mut CameraReceiver,
    pub mode: &'a mut u32,
    pub dirty: &'a mut u32,
    pub coefficients: &'a mut [u32; 16],
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
}

/// A query can leave the output location unchanged, even on failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraQuery {
    pub eax: u32,
    pub output: Option<Option<CameraInterface>>,
}

/// Arguments of World3D CreateObject at Control.dll RVA 0x238b0.
pub struct CameraCreation {
    pub object_type: u32,
    pub argument_a: u32,
    pub argument_b: u32,
    pub scene: CameraScene,
    pub index: u32,
    pub matrix: [u32; 16],
    pub flags: u32,
}

/// Calls and live owner reads made by the registration and mode procedures.
pub trait CameraReceiverHost {
    fn scene(&mut self) -> Option<CameraScene>;
    fn distribution_suspended(&mut self) -> u8;
    fn scene_kind(&mut self, scene: CameraScene, context: &mut CameraReceiverContext<'_>) -> u32;
    fn create(
        &mut self,
        arguments: CameraCreation,
        context: &mut CameraReceiverContext<'_>,
    ) -> Option<CameraWrapper>;
    fn delete(
        &mut self,
        wrapper: Option<CameraWrapper>,
        flags: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32;
    fn query(
        &mut self,
        wrapper: CameraWrapper,
        iid: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> CameraQuery;
    fn scalar(
        &mut self,
        camera: CameraInterface,
        value: u32,
        context: &mut CameraReceiverContext<'_>,
    );
    fn projection(
        &mut self,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> [u32; 8];
    fn set_projection(
        &mut self,
        camera: CameraInterface,
        value: [u32; 8],
        context: &mut CameraReceiverContext<'_>,
    );
    fn mesh(&mut self) -> Option<u32>;
    fn add_camera(
        &mut self,
        mesh: u32,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32;
    fn remove_camera(
        &mut self,
        mesh: u32,
        camera: CameraInterface,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32;
    fn flags(&mut self, camera: CameraInterface, context: &mut CameraReceiverContext<'_>) -> u32;
    fn set_flags(
        &mut self,
        camera: CameraInterface,
        flags: u32,
        context: &mut CameraReceiverContext<'_>,
    ) -> u32;
}

/// Null dereferences at the native boundary are exposed to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraReceiverError {
    MissingScene,
    MissingInterface,
    MissingMesh,
}

impl core::fmt::Display for CameraReceiverError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingScene => write!(f, "Control.dll RVA 0x238b0: missing scene"),
            Self::MissingInterface => write!(
                f,
                "Control.dll RVA 0x238b0/0x23a00: missing camera interface"
            ),
            Self::MissingMesh => write!(f, "Control.dll RVA 0x238b0: missing AniMesh"),
        }
    }
}

fn put_word(image: &mut [u8], offset: usize, value: u32) {
    image[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// Control.dll RVA 0x218b0. Initialize the shared 0x94-byte device prefix.
/// Vtables may be native addresses or normalized RVAs.
pub fn initialize_control_device_218b0(image: &mut [u8; 0x94], vtable: u32, secondary_vtable: u32) {
    for offset in [0x04, 0x0c, 0x10] {
        put_word(image, offset, 0);
    }
    put_word(image, 0x14, 0x3f80_0000);
    for offset in [0x1c, 0x20, 0x24] {
        put_word(image, offset, 0);
    }
    put_word(image, 0x18, secondary_vtable);
    put_word(image, 0x28, 0);
    image[0x2c] = 1;
    for offset in [0x30, 0x34, 0x38, 0x3c, 0x40, 0x48] {
        put_word(image, offset, 0);
    }
    put_word(image, 0x4c, 0x3f80_0000);
    put_word(image, 0x50, 0);
    put_word(image, 0x00, vtable);
}

/// Control.dll RVA 0x233d0, including the base constructor at 0x218b0.
/// Bytes the constructors leave uninitialized retain their previous values.
pub fn initialize_camera_233d0(
    image: &mut [u8; 0xdc],
    vtable: u32,
    base_vtable: u32,
    secondary_vtable: u32,
) {
    initialize_control_device_218b0(
        (&mut image[..0x94]).try_into().unwrap(),
        base_vtable,
        secondary_vtable,
    );
    let receiver = CameraReceiver::default();
    let motion = receiver.motion;
    for i in (0..3).rev() {
        put_word(image, 0x94 + i * 4, receiver.phase[i]);
    }
    put_word(image, 0xa0, motion.time_origin);
    put_word(image, 0xa4, 0x3f80_0000);
    put_word(image, 0xa8, 0);
    put_word(image, 0xac, 0x3f80_0000);
    for (offset, value) in [
        (0xb8, motion.target[2]),
        (0xb4, motion.target[1]),
        (0xb0, motion.target[0]),
        (0xc4, motion.offset[2]),
        (0xc0, motion.offset[1]),
        (0xbc, motion.offset[0]),
        (0xd0, motion.previous[2]),
        (0xcc, motion.previous[1]),
        (0xc8, motion.previous[0]),
    ] {
        put_word(image, offset, value);
    }
    image[0xd4] = motion.transitioning;
    put_word(image, 0xd8, 0);
    put_word(image, 0x38, 0);
    put_word(image, 0x00, vtable);
    put_word(image, 0x50, 0x200);
    put_word(image, 0xa4, motion.power);
    put_word(image, 0xa8, motion.frequency);
    put_word(image, 0xac, motion.transition_seconds);
}

/// Control.dll RVA 0x24110. Initialize the shared camera creation matrix.
pub fn initialize_camera_matrix_24110(matrix: &mut [u32; 16]) {
    *matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f80_0000;
    }
}

// The getter returns an x87 value and its caller stores it as binary32.
fn coefficient(context: &mut CameraReceiverContext<'_>, index: usize) -> u32 {
    crate::control::resource_value_on_stack(
        context.stack,
        0,
        index as u32,
        context.coefficients,
        0,
        |_, _, _, _| unreachable!("Control.dll RVA 0x21d00: plain coefficient"),
    );
    context.stack.fstp_m32()
}

/// Control.dll RVA 0x238b0. Register or remove the current camera wrapper.
pub fn register_camera_238b0(
    context: &mut CameraReceiverContext<'_>,
    initial_matrix: &[u32; 16],
    host: &mut dyn CameraReceiverHost,
) -> Result<(), CameraReceiverError> {
    let scene = host.scene().ok_or(CameraReceiverError::MissingScene)?;
    let kind_is_building = host.scene_kind(scene, context) == 3;
    if context.receiver.wrapper.is_none() {
        if host.distribution_suspended() != 0 && !kind_is_building {
            return Ok(());
        }
        let scene = host.scene().ok_or(CameraReceiverError::MissingScene)?;
        let wrapper = host.create(
            CameraCreation {
                object_type: 5,
                argument_a: 0,
                argument_b: 0,
                scene,
                index: u32::MAX,
                matrix: *initial_matrix,
                flags: 0,
            },
            context,
        );
        context.receiver.wrapper = wrapper;
        let Some(wrapper) = wrapper else {
            return Ok(());
        };
        let query = host.query(wrapper, 8, context);
        if let Some(output) = query.output {
            context.receiver.interface = output;
        }
        let camera = context
            .receiver
            .interface
            .ok_or(CameraReceiverError::MissingInterface)?;
        let scalar = coefficient(context, 2);
        host.scalar(camera, scalar, context);
        let camera = context
            .receiver
            .interface
            .ok_or(CameraReceiverError::MissingInterface)?;
        let mut projection = host.projection(camera, context);
        for i in 0..3 {
            projection[i + 3] = coefficient(context, i);
        }
        let camera = context
            .receiver
            .interface
            .ok_or(CameraReceiverError::MissingInterface)?;
        host.set_projection(camera, projection, context);
        let mesh = host.mesh().ok_or(CameraReceiverError::MissingMesh)?;
        let camera = context
            .receiver
            .interface
            .ok_or(CameraReceiverError::MissingInterface)?;
        host.add_camera(mesh, camera, context);
    }
    if let (Some(_), Some(camera)) = (context.receiver.wrapper, context.receiver.interface) {
        if host.distribution_suspended() != 0 && !kind_is_building {
            let mesh = host.mesh().ok_or(CameraReceiverError::MissingMesh)?;
            host.remove_camera(mesh, camera, context);
            host.delete(context.receiver.wrapper, 0, context);
            context.receiver.interface = None;
            context.receiver.wrapper = None;
        }
    }
    Ok(())
}

/// Control.dll RVA 0x21f30. Return the full EAX value of the mode write.
pub fn set_camera_word_21f30(mode: &mut u32, dirty: &mut u32, request: u32) -> u32 {
    if *mode == request {
        return request;
    }
    *mode = request;
    *dirty |= 0x0001_0000;
    *dirty
}

/// Control.dll RVA 0x23a00. Receiver flag commands retain all 32 flag bits.
pub fn set_camera_mode_23a00(
    context: &mut CameraReceiverContext<'_>,
    request: u32,
    host: &mut dyn CameraReceiverHost,
) -> Result<u32, CameraReceiverError> {
    if request & 0xf000 == 0 {
        return Ok(set_camera_word_21f30(context.mode, context.dirty, request));
    }
    let Some(wrapper) = context.receiver.wrapper else {
        return Ok(0);
    };
    if host.distribution_suspended() != 0 {
        return Ok(wrapper.0);
    }
    let query = host.query(wrapper, 8, context);
    let camera = query
        .output
        .flatten()
        .ok_or(CameraReceiverError::MissingInterface)?;
    let flags = host.flags(camera, context);
    let next = match request {
        0x1000 => flags | 0x20,
        0x2000 => flags & !0x20,
        0x4000 => flags ^ 0x20,
        _ => return Ok(flags),
    };
    Ok(host.set_flags(camera, next, context))
}

#[cfg(test)]
mod tests;
