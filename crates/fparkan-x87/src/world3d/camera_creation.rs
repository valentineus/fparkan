//! World3D class 5 creation with a null descriptor.

/// Inputs to World3D.dll RVA 0x7cb0 for class 5.
#[derive(Clone, Copy, Debug)]
pub struct CameraObjectCreation<'a, S> {
    /// Resource name address.
    pub name: u32,
    /// Resource metadata passed to the loader.
    pub metadata: u32,
    /// Parent and joint, or no parent.
    pub parent: Option<(S, u32)>,
    /// Optional transform matrix in the caller's storage.
    pub matrix: Option<&'a [u32; 16]>,
}

/// The live loader and virtual-call boundaries used during camera creation.
pub trait CameraCreationHost {
    /// A scene returned by the host's loader.
    type Scene: Copy;
    /// The interface returned by a successful query for IID 0x0a.
    type Interface0a: Copy;
    /// A failure in a host operation.
    type Error;

    /// World3D.dll RVA 0x7a50, including the loader and owner query for IID 6.
    fn load_camera_7a50(&mut self, args: [u32; 4]) -> Result<Option<Self::Scene>, Self::Error>;
    /// Format the load failure at World3D.dll RVA 0x1708e.
    fn format_load_failure_1708e(&mut self, name: u32, metadata: u32) -> Result<(), Self::Error>;
    /// Report the formatted failure at World3D.dll RVA 0x28e0.
    fn report_load_failure_028e0(&mut self) -> Result<(), Self::Error>;
    /// Scene virtual slot +0x28.
    fn set_id(&mut self, scene: Self::Scene, id: u32) -> Result<(), Self::Error>;
    /// Scene virtual slot +0x38.
    fn set_clock(&mut self, scene: Self::Scene, clock: u32) -> Result<(), Self::Error>;
    /// Scene virtual slot +0x1c.
    fn set_matrix(
        &mut self,
        scene: Self::Scene,
        selector: u32,
        matrix: &[u32; 16],
    ) -> Result<(), Self::Error>;
    /// Query the scene for IID 0x0a.
    fn query_0a(&mut self, scene: Self::Scene) -> Result<Option<Self::Interface0a>, Self::Error>;
    /// Parent virtual slot +0x10.
    fn add_child(
        &mut self,
        parent: Self::Scene,
        child: Self::Scene,
        joint: u32,
    ) -> Result<(), Self::Error>;
    /// Read the parent's ID through virtual slot +0x24.
    fn parent_id(&mut self, parent: Self::Scene) -> Result<u32, Self::Error>;
    /// Bind the controller through the queried interface's virtual slot +0x24.
    fn bind_controller(
        &mut self,
        interface: Self::Interface0a,
        parent_id: u32,
        zero: u32,
    ) -> Result<(), Self::Error>;
    /// Scene virtual slot +0x34.
    fn message(&mut self, scene: Self::Scene, args: [u32; 3]) -> Result<(), Self::Error>;
    /// World3D.dll global +0x32a38, read after the first scene message.
    fn game_ms_32a38(&mut self) -> u32;
}

/// World3D.dll RVA 0x7cb0. Create class 5 with a null descriptor.
///
/// The loader owns the returned scene. No game registration is performed here.
///
/// # Errors
/// Propagates errors from the loader, failure reporting, and virtual calls.
pub fn create_camera_07cb0<H: CameraCreationHost>(
    host: &mut H,
    args: CameraObjectCreation<'_, H::Scene>,
) -> Result<Option<H::Scene>, H::Error> {
    let Some(scene) = host.load_camera_7a50([args.name, args.metadata, 0, u32::MAX])? else {
        host.format_load_failure_1708e(args.name, args.metadata)?;
        host.report_load_failure_028e0()?;
        return Ok(None);
    };
    host.set_id(scene, 0)?;
    host.set_clock(scene, 0)?;
    if let Some(matrix) = args.matrix {
        let selector = match args.parent {
            None => 2,
            Some((_, u32::MAX)) => 0,
            Some(_) => 1,
        };
        host.set_matrix(scene, selector, matrix)?;
    }
    if let Some((parent, joint)) = args.parent {
        let interface = host.query_0a(scene)?;
        host.add_child(parent, scene, joint)?;
        if let Some(interface) = interface {
            let parent_id = host.parent_id(parent)?;
            host.bind_controller(interface, parent_id, 0)?;
        }
    }
    host.message(scene, [6, 7, 0])?;
    let game_ms = host.game_ms_32a38();
    host.set_clock(scene, game_ms)?;
    host.message(scene, [6, 12, 0])?;
    Ok(Some(scene))
}

#[cfg(test)]
mod tests;
