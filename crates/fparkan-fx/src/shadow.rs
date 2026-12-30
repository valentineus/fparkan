//! CPU reference implementation of the native projected shadow path.
//!
//! The original renderer keeps shadow pages in one 256 by 256 ARGB4444
//! texture.  This module deliberately keeps that work independent from a
//! graphics backend: callers provide caster meshes and world-space receiver
//! triangles, and receive an RGBA8 atlas plus ordinary projected geometry.

use std::error::Error;
use std::fmt;
use std::sync::Arc;

use fparkan_x87::ngi32::{
    create::{renderer_mut, renderer_ref, RENDERER_BYTES, RENDERER_VTABLE},
    driver::Heap,
    projection::{project_with_world_checked, world_matrix},
    render::{set_world_8090, Com, Globals},
    rows,
};
use fparkan_x87::terrain::shadow::scale_shadow_matrix_30d00;
use fparkan_x87::terrain::{buffering_camera::BufferingCamera, camera::Camera};
use fparkan_x87::X87Stack;

use crate::environment::{EnvironmentSystem, NativeRng};
use fparkan_terrain::shade_frame::lod::lod_2b6b0;
use fparkan_terrain::shade_frame::{age_pages_31ea0, construct_page_281f0};

mod pages;

/// The renderer calls needed by the live CShade texture. Handles are the
/// same ones held by the Ngi32 heap and the DirectDraw adapter.
pub trait ShadowCom: Com {
    /// IDirectDrawSurface7::Lock for the selected Ngi32 texture level.
    fn shadow_lock(
        &mut self,
        heap: &mut Heap,
        surface: u32,
        rect: u32,
        desc: &mut [u32; 31],
        flags: u32,
        event: u32,
    ) -> u32;
    /// IDirectDrawSurface7::Unlock for the selected Ngi32 texture level.
    fn shadow_unlock(&mut self, heap: &mut Heap, surface: u32, rect: u32) -> u32;
    /// Return the adapter's borrowed storage after a fault without executing
    /// Ngi32's Unlock or flushing pending spans.
    fn shadow_abandon_lock(&mut self, heap: &mut Heap, surface: u32);
    /// The CRT allocation used by Ngi32's projection buffer.
    fn shadow_alloc(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32;
    /// The corresponding CRT deletion.
    fn shadow_free(&mut self, heap: &mut Heap, block: u32, rva: u32);
}

type ShadowRenderer<'a> = (u32, &'a mut Heap, &'a mut Globals, &'a mut dyn ShadowCom);
const STANDALONE_SHADE: u32 = 0x3140_0000;

/// Native shadow atlas width in texels.
pub const SHADOW_ATLAS_WIDTH: usize = 256;
/// Native shadow atlas height in texels.
pub const SHADOW_ATLAS_HEIGHT: usize = 256;
/// Number of native page slots.
pub const SHADOW_PAGE_COUNT: usize = 28;
/// Default number of shadow records per frame and the standalone limit.
/// The live CShade selection uses Terrain's `globals[6]`.
pub const SHADOW_MAX_ACTIVE_CASTERS: usize = 20;
/// Native primary directional-light flag.
pub const SHADOW_PRIMARY_DIRECTIONAL_FLAG: u32 = 0x0800_0000;
/// Full receiver flag used by the ordinary shadow query.
///
/// `ShadowTriangle::mask` contains the full decoded face flags.  The native
/// general query excludes a triangle when this bit is present.
pub const SHADOW_RECEIVER_MASK: u32 = 0x2000;
/// Compact query mask passed to the native four-ray world call.
pub const SHADOW_FOUR_RAY_QUERY_MASK_COMPACT: u32 = 0x8008;
/// Full receiver flags produced by expanding [`SHADOW_FOUR_RAY_QUERY_MASK_COMPACT`].
///
/// Terrain expands the compact descriptor before testing a receiver triangle,
/// so this is the mask that belongs in `ShadowTriangle::mask` comparisons.
pub const SHADOW_FOUR_RAY_MASK: u32 = 0x0020_0020;
const SHADOW_PROJECTION_EPSILON: f32 = -1.175_494_4e-37;
const SHADOW_CLIP_EPSILON: f32 = f32::MIN_POSITIVE;
const SHADOW_QUAD_UV_MAX: f32 = 0.99;
const SHADOW_ATLAS_PITCH: usize = SHADOW_ATLAS_WIDTH * 2;
// Ngi32.dll RVA 0x10310
const EMPTY_SHADOW_SPAN: rows::Span = [
    i32::MAX as u32,
    i32::MIN as u32,
    0,
    i32::MAX as u32,
    i32::MIN as u32,
    0,
];

/// Bounding sphere used by native light selection and page projection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowSphere {
    /// World-space center.
    pub center: [f32; 3],
    /// Radius in world units.
    pub radius: f32,
}

/// World-space triangle used by a caster or receiver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowTriangle {
    /// Triangle positions in world space.
    pub positions: [[f32; 3]; 3],
    /// World-space normal.  `new` derives this value when the caller does not
    /// already have the native normal.
    pub normal: [f32; 3],
    /// Full decoded native face flags used as receiver exclusion bits.
    pub mask: u32,
}

/// A shadow caster with a world-space pose and bounds.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowCaster {
    /// Stable caster id from the caller's object table.
    pub id: u32,
    /// Native object axes.  Each entry is one world-space axis.
    pub world_axes: [[f32; 3]; 3],
    /// Native bounding sphere.
    pub sphere: ShadowSphere,
    /// Native object kind (`3` is the building path and `4` is the four-ray
    /// actor path).
    pub native_kind: u32,
    /// Entire visible UNIT triangle set in world space, used when `nodes` is `None`.
    pub triangles: Vec<ShadowTriangle>,
    /// Ordered local meshes and their poses. `Some` selects the indexed mesh path.
    pub nodes: Option<Vec<ShadowNode>>,
}

/// A visible MSH node and its indexed shadow batches.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowNode {
    /// Index of the node's UNIT component.
    pub component_index: usize,
    /// Index of this node in the component mesh.
    pub node_index: usize,
    /// Row-major transform before scaling its three basis columns.
    pub unscaled_world_from_local: [f32; 16],
    /// Scale factors applied for each selected batch.
    pub scale: [f32; 3],
    /// Batches in mesh order.
    pub batches: Arc<[ShadowBatch]>,
}

/// An indexed local-space mesh batch for a single shadow LOD.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowBatch {
    /// LOD at which the original shadow pass submits this batch.
    pub lod: u8,
    /// Complete local vertex stream in source order.
    pub positions: Vec<[f32; 3]>,
    /// Triangle indices in source order.
    pub indices: Vec<u16>,
}

/// Camera values consumed by the native projected-size shadow LOD test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowCamera {
    /// World-space camera position.
    pub position: [f32; 3],
    /// Viewport width in pixels.
    pub viewport_width: f32,
    /// Horizontal field of view in radians.
    pub horizontal_fov: f32,
}

/// Native shadow quality controls used by the page allocator and LOD test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowLodSettings {
    /// Minimum building LOD (`kind == 3`).
    pub building_min_lod: u8,
    /// Building screen-size multiplier.
    pub building_detail: f32,
    /// Minimum BTLU/robot LOD (`kind == 4`).
    pub robot_min_lod: u8,
    /// Robot screen-size multiplier.
    pub robot_detail: f32,
}

impl Default for ShadowLodSettings {
    fn default() -> Self {
        Self {
            building_min_lod: 1,
            building_detail: 1.0,
            robot_min_lod: 1,
            robot_detail: 1.0,
        }
    }
}

/// Projected robot shadow settings selected by the GOG render presets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RobotShadowQuality {
    /// Whether robot silhouettes enter the projected shadow pass.
    pub enabled: bool,
    /// Screen-size multiplier used to select the shadow LOD.
    pub detail: f32,
    /// Number of blur passes on a newly rasterized silhouette.
    pub smooth_passes: u32,
    refresh_mask: u32,
}

impl RobotShadowQuality {
    /// Resolves the values passed from `RENDER_QUALITY` to Terrain.dll.
    pub const fn from_render_quality(quality: Option<i32>) -> Self {
        match quality {
            Some(0) => Self {
                enabled: false,
                detail: 1.0,
                smooth_passes: 1,
                refresh_mask: 1,
            },
            // CShade expands the stored selector 2 to the two-bit mask 3.
            Some(1) => Self {
                enabled: true,
                detail: 0.5,
                smooth_passes: 0,
                refresh_mask: 3,
            },
            _ => Self {
                enabled: true,
                detail: 1.0,
                smooth_passes: 1,
                refresh_mask: 1,
            },
        }
    }
}

impl Default for RobotShadowQuality {
    fn default() -> Self {
        Self::from_render_quality(None)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ShadowCacheSlot {
    caster: u32,
    projection: Option<ShadowProjection>,
}

/// Cached raster and projection, with a CShade block for standalone callers.
#[derive(Clone, Debug)]
pub struct ShadowPageCache {
    slots: [Option<ShadowCacheSlot>; SHADOW_PAGE_COUNT],
    atlas_rgba8: Vec<u8>,
    spans: [rows::Span; SHADOW_ATLAS_HEIGHT],
    frame_index: Option<u64>,
    rng: NativeRng,
    robot_quality: RobotShadowQuality,
    standalone_heap: Heap,
}

impl Default for ShadowPageCache {
    fn default() -> Self {
        Self {
            slots: [None; SHADOW_PAGE_COUNT],
            atlas_rgba8: vec![0; SHADOW_ATLAS_WIDTH * SHADOW_ATLAS_HEIGHT * 4],
            spans: [EMPTY_SHADOW_SPAN; SHADOW_ATLAS_HEIGHT],
            frame_index: None,
            rng: NativeRng::new(1),
            robot_quality: RobotShadowQuality::default(),
            standalone_heap: Heap::default(),
        }
    }
}

impl ShadowPageCache {
    /// Creates an empty page cache with the selected robot shadow cadence.
    pub fn with_robot_quality(robot_quality: RobotShadowQuality) -> Self {
        Self {
            robot_quality,
            ..Self::default()
        }
    }

    /// The robot shadow settings attached to this mission's page cache.
    pub fn robot_quality(&self) -> RobotShadowQuality {
        self.robot_quality
    }

    /// Terrain.dll RVA 0x27d40, initializes the shared CRT random state.
    pub fn seed_terrain_27d40(&mut self, environment: Option<&mut EnvironmentSystem>, seed: u32) {
        let rng = match environment {
            Some(environment) => &mut environment.rng,
            None => &mut self.rng,
        };
        rng.srand(seed);
    }

    /// Builds a frame while preserving page ownership across calls.
    /// Use the same index to redraw the current frame after a resize.
    pub fn build(
        &mut self,
        frame_index: u64,
        scene: ShadowScene<'_>,
    ) -> Result<ShadowFrame, ShadowError> {
        self.begin_standalone_frame(frame_index);
        let mut settings = [0; 36];
        settings[6] = SHADOW_MAX_ACTIVE_CASTERS as u32;
        settings[12] = self.robot_quality.refresh_mask;
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        build_shadow_frame_inner(
            scene,
            Some(self),
            0,
            None,
            None,
            &settings,
            None,
            &mut stack,
            &mut mxcsr,
        )
        .map(|(frame, _)| frame)
    }

    /// Builds a frame using CShade's real renderer and the atlas surface renderer.
    #[allow(clippy::too_many_arguments)]
    pub fn build_with_renderer(
        &mut self,
        scene: ShadowScene<'_>,
        terrain_camera: Option<(&mut Camera, &BufferingCamera)>,
        settings: &[u32; 36],
        environment: Option<&mut EnvironmentSystem>,
        shade: u32,
        surface_renderer: u32,
        heap: &mut Heap,
        globals: &mut Globals,
        com: &mut dyn ShadowCom,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<(ShadowFrame, usize), ShadowError> {
        build_shadow_frame_inner(
            scene,
            Some(self),
            surface_renderer,
            Some((shade, heap, globals, com)),
            terrain_camera,
            settings,
            environment,
            stack,
            mxcsr,
        )
    }

    /// Clears cached raster data, projections and the standalone CShade block.
    /// The live CShade belongs to the renderer.
    pub fn clear(&mut self) {
        self.slots = [None; SHADOW_PAGE_COUNT];
        self.frame_index = None;
        self.standalone_heap = Heap::default();
        self.atlas_rgba8.fill(0);
        self.spans.fill(EMPTY_SHADOW_SPAN);
    }

    /// Diagnostic page lookup. A caster can own a page in each of the two groups.
    /// Standalone uses the youngest age; the renderer path finds the first cached slot.
    #[must_use]
    pub fn page_slot(&self, caster: u32) -> Option<usize> {
        if self.standalone_heap.blocks.contains_key(&STANDALONE_SHADE) {
            let owner = caster.checked_mul(2)?.checked_add(1)?;
            return (0..SHADOW_PAGE_COUNT)
                .filter_map(|index| {
                    let page = STANDALONE_SHADE + 0xd3c + 0x4c * index as u32;
                    (self.standalone_heap.word(page, 0x30c08) == owner)
                        .then(|| (index, self.standalone_heap.word(page + 4, 0x30c31)))
                })
                .min_by_key(|&(_, age)| age)
                .map(|(index, _)| index);
        }
        self.slots
            .iter()
            .position(|slot| slot.is_some_and(|slot| slot.caster == caster))
    }

    fn begin_standalone_frame(&mut self, frame_index: u64) {
        let heap = &mut self.standalone_heap;
        if !heap.blocks.contains_key(&STANDALONE_SHADE) {
            heap.blocks.insert(STANDALONE_SHADE, vec![0; 0x1950 / 4]);
            for index in 0..SHADOW_PAGE_COUNT {
                construct_page_281f0(heap, STANDALONE_SHADE + 0xd3c + 0x4c * index as u32);
            }
            heap.set_word(STANDALONE_SHADE + 0x15f8, 1, 0x2a789);
            heap.set_word(STANDALONE_SHADE + 0x15fc, 1, 0x2a795);
        } else if self.frame_index != Some(frame_index) {
            age_pages_31ea0(heap, STANDALONE_SHADE, 0);
        } else {
            // The standalone redraw gets the same budget without advancing page ages.
            heap.set_word(STANDALONE_SHADE + 0xd38, 0, 0x31eb4);
        }
        heap.set_word(STANDALONE_SHADE + 0xbd4, frame_index as u32, 0x2a6be);
        self.frame_index = Some(frame_index);
    }
}

/// Native light records that can contribute to projected shadows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShadowLight {
    /// A directional sun or moon light.
    Directional {
        /// Native world-space direction.
        direction: [f32; 3],
        /// RGB intensity.
        rgb: [f32; 3],
        /// Whether the native slot is live.
        active: bool,
        /// Native light flags.
        flags: u32,
    },
    /// A native point light.
    Point {
        /// World-space point-light position.
        position: [f32; 3],
        /// RGB intensity.
        rgb: [f32; 3],
        /// Light range.
        range: f32,
        /// Native attenuation coefficients.
        coefficients: [f32; 3],
        /// Whether the native slot is live.
        active: bool,
        /// Native light flags.
        flags: u32,
    },
}

/// The projection transform and opacity used by one atlas page.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShadowProjection {
    /// Row-major matrix from shadow-local coordinates to world space.
    pub world_from_shadow: [f32; 16],
    /// Row-major matrix from world space to shadow-local coordinates.
    pub shadow_from_world: [f32; 16],
    /// Shadow axis (`M.Z`) used by the native receiver test.
    pub shadow_axis: [f32; 3],
    /// Shadow opacity before the receiver normal term.
    pub opacity: f32,
    /// Upper and lower native extrusion distances along `shadow_axis`.
    pub upper_distance: f32,
    pub lower_distance: f32,
    /// Maximum light strength used by receiver opacity.
    light_strength: f32,
}

/// One occupied native atlas page.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShadowPage {
    /// Top-left atlas origin.
    pub origin: [u32; 2],
    /// Page side in texels, either 64 or 32.
    pub size: u32,
    /// Caster assigned to this page.
    caster: u32,
    /// Native projection transform for this page.
    pub projection: ShadowProjection,
}

/// One vertex of a projected receiver shadow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowVertex {
    /// World-space receiver position.
    pub position: [f32; 3],
    /// Normalized UV into the 256 by 256 atlas.
    pub uv: [f32; 2],
    /// Receiver alpha after native light and normal terms.
    pub alpha: f32,
    /// Receiver normal passed to the backend.
    pub normal: [f32; 3],
}

/// CPU-produced shadow frame.
#[derive(Clone, Debug, PartialEq)]
pub struct ShadowFrame {
    /// RGBA8 atlas.  Native `F000` texels become `[0, 0, 0, 255]`.
    pub atlas_rgba8: Vec<u8>,
    /// Projected receiver vertices.
    pub vertices: Vec<ShadowVertex>,
    /// Triangle-list indices into [`ShadowFrame::vertices`].
    pub indices: Vec<u32>,
}

/// Inputs for one shadow build.
pub struct ShadowScene<'a> {
    /// Active light records.
    pub lights: &'a [ShadowLight],
    /// Visible world-space casters.
    pub casters: &'a [ShadowCaster],
    /// World-space receiver triangles.
    pub receivers: &'a [ShadowTriangle],
    /// Native fade multiplier before the `0.2` opacity scale.
    pub fade: f32,
    /// Native blur passes: zero, forward once, or forward then reverse.
    pub smooth_passes: u32,
    /// Camera used for native projected-size LOD selection.  `None` keeps the
    /// CPU reference useful for callers that already performed visibility and
    /// LOD selection upstream.
    pub camera: Option<ShadowCamera>,
    /// Native shadow quality controls.
    pub lod: ShadowLodSettings,
}

/// Shadow build failures at the renderer trust boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ShadowError {
    /// A caller supplied a non-finite or otherwise unusable value.
    InvalidInput(&'static str),
    /// The renderer did not supply a locked pixel buffer.
    SurfaceUnavailable(u32),
    /// Ngi32 attempted to write a projected vertex after allocation returned null.
    ProjectionWriteFault(u32),
}

impl fmt::Display for ShadowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(field) => write!(f, "invalid shadow input: {field}"),
            Self::SurfaceUnavailable(hr) => {
                write!(f, "shadow surface Lock returned no pixels ({hr:#010x})")
            }
            Self::ProjectionWriteFault(vertex) => {
                write!(
                    f,
                    "Ngi32.dll RVA 0x10920: null projection write at vertex {vertex}"
                )
            }
        }
    }
}

impl Error for ShadowError {}

/// Builds one native-style projected shadow frame.
pub fn build_shadow_frame(scene: ShadowScene<'_>) -> Result<ShadowFrame, ShadowError> {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    build_shadow_frame_inner(
        scene, None, 0, None, None, &[0; 36], None, &mut stack, &mut mxcsr,
    )
    .map(|(frame, _)| frame)
}

// Terrain.dll RVA 0x30640 @0x30651..0x308a7, от проверки флагов до выбора страницы.
fn assign_30640(
    heap: &mut Heap,
    rng: &mut NativeRng,
    shade: u32,
    stack: &mut X87Stack,
    caster: &ShadowCaster,
    camera: Option<ShadowCamera>,
    lod_settings: ShadowLodSettings,
    settings: &[u32; 36],
    live_camera: Option<(&mut Camera, &BufferingCamera)>,
    trace: bool,
    visible_casters: &mut usize,
) -> Result<Option<(usize, u32, bool)>, ShadowError> {
    if heap.word(shade.wrapping_add(0x15f8), 0x30651) == 0
        && heap.word(shade.wrapping_add(0x15fc), 0x3065b) == 0
    {
        return Ok(None);
    }
    let kind = caster.native_kind;
    heap.set_word(shade.wrapping_add(0xd2c), kind, 0x306a4);
    let enabled = if kind == 4 {
        heap.word(shade.wrapping_add(0x15f8), 0x306ac)
    } else {
        heap.word(shade.wrapping_add(0x15fc), 0x306b4)
    };
    if enabled == 0 {
        heap.set_byte(shade.wrapping_add(0xd34), 0, 0x306bf);
        return Ok(None);
    }
    if heap.word(shade.wrapping_add(0xd38), 0x306d1) == settings[6] {
        heap.set_byte(shade.wrapping_add(0xd34), 0, 0x306e2);
        return Ok(None);
    }
    // Two normalized, distinct nonnull handles for the two AniMesh interfaces.
    let id = caster.id;
    let owner =
        id.checked_mul(2)
            .and_then(|v| v.checked_add(1))
            .ok_or(ShadowError::InvalidInput(
                "Terrain.dll RVA 0x30640: owner handle overflow",
            ))?;
    let aux = owner.checked_add(1).ok_or(ShadowError::InvalidInput(
        "Terrain.dll RVA 0x30640: auxiliary handle overflow",
    ))?;
    heap.set_word(shade.wrapping_add(0xcdc), owner, 0x306fb);
    let has_live_camera = live_camera.is_some();
    if has_live_camera {
        let [x, y, z] = caster.sphere.center.map(f32::to_bits);
        let sphere = [x, y, z, caster.sphere.radius.to_bits()];
        let before = trace.then(|| *stack);
        let (eax, index, ecx, expanded) =
            fparkan_x87::terrain::shadow::shadow_visibility_30640(stack, heap, shade, sphere);
        if let Some(before) = before {
            let ptr = heap.word(shade.wrapping_add(0x76c), 0x320f5);
            let sw = before.status;
            let tags = before.tags;
            eprintln!(
                "ngi32_coverage terrain_sphere shade={shade:08x} ptr={ptr:08x} id={:08x} sphere={sphere:08x?} sw={sw:04x} tags={tags:04x} expanded={expanded:08x} eax={eax:08x} index={index:08x} ecx={ecx:08x} sw_out={:04x} tags_out={:04x} st={:02x?} st_out={:02x?} kind={kind:08x}",
                caster.id, stack.status, stack.tags, before.st.as_flattened(), stack.st.as_flattened()
            );
        }
        if eax & 255 == 0 {
            return Ok(None);
        }
    }
    let si = shade.wrapping_add(4);
    let lod = if let Some((owner, component)) = live_camera {
        if heap.word(si, 0x30768) != 0x100650e8 {
            return Err(ShadowError::InvalidInput(
                "Terrain.dll RVA 0x30768: unsupported CShade interface vtable",
            ));
        }
        let sphere_ptr = si.wrapping_add(0x15e4);
        let sphere =
            std::array::from_fn(|i| heap.word(sphere_ptr.wrapping_add(4 * i as u32), 0x30768));
        let settings =
            std::array::from_fn(|i| heap.word(si.wrapping_add(0x164c + 4 * i as u32), 0x30768));
        let before = trace.then(|| *stack);
        let (eax, ecx, edx, pixels) = lod_2b6b0(
            stack, si, owner, component, sphere_ptr, sphere, kind, settings,
        )
        .map_err(ShadowError::InvalidInput)?;
        if let Some(before) = before {
            let id = caster.id;
            let component_va = owner[0x19c / 4];
            let init = component[0x288 / 4] & 255;
            let rect = &component[0x10 / 4..0x20 / 4];
            let fov = component[0x234 / 4];
            let matrix = &owner[0x60 / 4..0xa0 / 4];
            eprintln!("ngi32_coverage terrain_lod shade={shade:08x} id={id:08x} kind={kind:08x} si={si:08x} sphere_ptr={sphere_ptr:08x} component={component_va:08x} init={init:08x} rect={rect:08x?} fov={fov:08x} matrix={matrix:08x?} sphere={sphere:08x?} settings={settings:08x?} sw={:04x} tags={:04x} st={:02x?} eax={eax:08x} ecx={ecx:08x} edx={edx:08x} pixels={pixels:08x} sw_out={:04x} tags_out={:04x} st_out={:02x?}",
                before.status, before.tags, before.st.as_flattened(), stack.status, stack.tags, stack.st.as_flattened());
        }
        eax
    } else if let Some(camera) = camera {
        projected_shadow_lod(stack, si, caster, camera, lod_settings)?
    } else {
        0
    };
    if has_live_camera {
        *visible_casters += 1;
    }
    let before = trace.then(|| {
        (
            heap.word(shade.wrapping_add(0xbd4), 0x30847),
            heap.word(shade.wrapping_add(0xd38), 0x306d1),
            rng.state(),
        )
    });
    let mut index = 0;
    let mut again = 0;
    let mut phase = 0;
    // Only AL of search_30be0 and the output locals are used. The local stack
    // addresses can therefore be relative to zero on this path.
    let (_, page) = pages::select_3076b(
        heap,
        rng,
        shade.wrapping_add(4),
        owner,
        aux,
        lod,
        settings,
        0,
        &mut index,
        &mut again,
        &mut phase,
    );
    if let Some((tick, count, seed)) = before {
        let page = page.unwrap_or(0);
        let skip = heap.byte(shade.wrapping_add(0x158c), 0x308f1);
        let active = heap.byte(shade.wrapping_add(0xd34), 0x3088d);
        let n = heap.word(shade.wrapping_add(0xd38), 0x30880);
        eprintln!("ngi32_coverage terrain_page shade={shade:08x} id={id:08x} owner={owner:08x} aux={aux:08x} lod={lod:08x} kind={kind:08x} tick={tick:08x} count={count:08x} seed={seed:08x} page={page:08x} index={index:08x} again={again:08x} phase={phase:08x} skip={skip:08x} active={active:08x} n={n:08x} rng={:08x}", rng.state());
    }
    let Some(_) = page else {
        return Ok(None);
    };
    let skip = heap.byte(shade.wrapping_add(0x158c), 0x308f1) != 0;
    Ok(Some((index as usize, lod, skip)))
}

fn build_shadow_frame_inner(
    scene: ShadowScene<'_>,
    mut cache: Option<&mut ShadowPageCache>,
    surface_renderer: u32,
    mut renderer: Option<ShadowRenderer<'_>>,
    mut terrain_camera: Option<(&mut Camera, &BufferingCamera)>,
    terrain_settings: &[u32; 36],
    mut environment: Option<&mut EnvironmentSystem>,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> Result<(ShadowFrame, usize), ShadowError> {
    if !scene.fade.is_finite() || scene.fade < 0.0 {
        return Err(ShadowError::InvalidInput("fade"));
    }
    if let Some(camera) = scene.camera {
        if !camera.position.iter().all(|value| value.is_finite())
            || !camera.viewport_width.is_finite()
            || camera.viewport_width <= 0.0
            || !camera.horizontal_fov.is_finite()
            || camera.horizontal_fov <= 0.0
        {
            return Err(ShadowError::InvalidInput("shadow camera"));
        }
    }
    if !scene.lod.building_detail.is_finite()
        || scene.lod.building_detail <= 0.0
        || !scene.lod.robot_detail.is_finite()
        || scene.lod.robot_detail <= 0.0
    {
        return Err(ShadowError::InvalidInput("shadow LOD settings"));
    }
    for light in scene.lights {
        validate_light(light)?;
    }
    for receiver in scene.receivers {
        validate_triangle(receiver, "receiver")?;
    }

    let mut frame = ShadowFrame {
        atlas_rgba8: vec![0; SHADOW_ATLAS_WIDTH * SHADOW_ATLAS_HEIGHT * 4],
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    let mut pages = Vec::new();

    let has_terrain_camera = terrain_camera.is_some();
    let mut visible_casters = if has_terrain_camera {
        0
    } else {
        scene.casters.len()
    };
    let trace = renderer.is_some()
        && std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"));
    let mut assignments = Vec::new();
    if let Some(cache) = cache.as_deref_mut() {
        for caster in scene.casters {
            let (shade, heap) = match renderer.as_mut() {
                Some((shade, heap, _, _)) => (*shade, &mut **heap),
                None => (STANDALONE_SHADE, &mut cache.standalone_heap),
            };
            if shade == 0 {
                return Err(ShadowError::InvalidInput(
                    "Terrain.dll RVA 0x30640: null CShade",
                ));
            }
            let rng = match environment.as_deref_mut() {
                Some(environment) => &mut environment.rng,
                None => &mut cache.rng,
            };
            let Some((slot, lod, skip)) = assign_30640(
                heap,
                rng,
                shade,
                stack,
                caster,
                scene.camera,
                scene.lod,
                terrain_settings,
                terrain_camera
                    .as_mut()
                    .map(|(owner, component)| (&mut **owner, *component)),
                trace,
                &mut visible_casters,
            )?
            else {
                continue;
            };
            validate_caster(caster)?;
            if !cache.slots[slot].is_some_and(|entry| entry.caster == caster.id) {
                cache.slots[slot] = Some(ShadowCacheSlot {
                    caster: caster.id,
                    projection: None,
                });
            }
            let Some(contribution) = select_light(caster, scene.lights) else {
                heap.set_byte(shade.wrapping_add(0xd34), 0, 0x308cc);
                continue;
            };
            assignments.push((slot, caster, lod, skip, contribution));
        }
    } else {
        let mut candidates = Vec::with_capacity(scene.casters.len().min(SHADOW_MAX_ACTIVE_CASTERS));
        for caster in scene.casters {
            validate_caster(caster)?;
            let lod = match scene.camera {
                Some(camera) => {
                    projected_shadow_lod(stack, STANDALONE_SHADE + 4, caster, camera, scene.lod)?
                }
                None => 0,
            };
            if lod >= 8 {
                continue;
            }
            candidates.push((caster, lod));
            if candidates.len() == SHADOW_MAX_ACTIVE_CASTERS {
                break;
            }
        }
        for (slot, (caster, lod)) in candidates.into_iter().enumerate() {
            if let Some(contribution) = select_light(caster, scene.lights) {
                assignments.push((slot, caster, lod, false, contribution));
            }
        }
    }

    let mut updated_pages = Vec::new();
    for (slot, caster, lod, skip, contribution) in assignments {
        let (origin, size) = if let Some((shade, heap, _, _)) = renderer.as_ref() {
            let texture = heap.word(shade.wrapping_add(0x15e0), 0x30b93);
            shadow_texture_page(heap, texture, slot)?
        } else {
            native_page_layout(slot)
        };
        let mut projection = make_projection(caster, contribution, scene.fade)?;
        let reused = if skip {
            cache
                .as_deref()
                .and_then(|cache| cache.slots[slot]?.projection)
        } else {
            None
        };
        if skip && renderer.is_some() && reused.is_none() {
            return Err(ShadowError::InvalidInput(
                "Terrain.dll RVA 0x30add: retained shadow projection unavailable",
            ));
        }
        if let Some(previous) = reused {
            for row in 0..3 {
                for column in 0..3 {
                    projection.world_from_shadow[row * 4 + column] =
                        previous.world_from_shadow[row * 4 + column];
                    projection.shadow_from_world[row * 4 + column] =
                        previous.shadow_from_world[row * 4 + column];
                }
                let inverse_axis = [
                    projection.shadow_from_world[row * 4],
                    projection.shadow_from_world[row * 4 + 1],
                    projection.shadow_from_world[row * 4 + 2],
                ];
                projection.shadow_from_world[row * 4 + 3] =
                    -dot(inverse_axis, caster.sphere.center);
            }
            projection.shadow_axis = previous.shadow_axis;
            copy_shadow_page(
                &cache
                    .as_deref()
                    .expect("reused page belongs to cache")
                    .atlas_rgba8,
                &mut frame.atlas_rgba8,
                origin,
                size,
            );
        } else {
            updated_pages.push((slot, origin, size, caster, lod, projection));
        }
        pages.push(ShadowPage {
            origin: [origin[0] as u32, origin[1] as u32],
            size: size as u32,
            caster: caster.id,
            projection,
        });
    }

    if !updated_pages.is_empty() {
        let mut surface: rows::Surface;
        let records_base: u32;
        let records: Vec<[u32; 8]>;
        let mut texture = 0;
        let mut lock_hresult = 0;
        let mut pixel_memory = Heap::default();
        let mut span_words = Vec::new();
        let mut standalone_pixels = Vec::new();
        let mut points = Vec::new();
        let first_slot = updated_pages[0].0 as u32;

        if let Some((shade, heap, globals, com)) = renderer.as_mut() {
            // CShade+0xd28 owns the Terrain wrapper. Its +4 is also
            // published at CShade+0x15e0. 0x320ac stores the Lock return
            // in the wrapper's +8 field.
            let wrapper = heap.word(shade.wrapping_add(0xd28), 0x30b93);
            texture = heap.word(wrapper.wrapping_add(4), 0x320a3);
            assert_eq!(texture, heap.word(shade.wrapping_add(0x15e0), 0x302cd));
            assert_eq!(
                heap.word(texture, 0x30b93),
                fparkan_x87::ngi32::texture_object::LOCKABLE_VTABLE,
                "Terrain.dll RVA 0x30b93: expected CShade's lockable texture"
            );
            surface = heap.blocks[&texture]
                .as_slice()
                .try_into()
                .expect("CShade lockable texture");
            assert_eq!(
                surface[27], 0,
                "Terrain.dll 0x30b93: texture already locked"
            );
            assert_eq!(surface[33] & 255, 0, "Terrain.dll 0x30b93: pending spans");
            records_base = surface[9];
            records = heap.blocks[&records_base].as_chunks::<8>().0.to_vec();
            rows::select(
                &mut surface,
                &mut [],
                &mut [],
                stack,
                &records,
                records_base,
                first_slot,
                0,
            );
            let lock_result = rows::lock(
                &mut surface,
                texture,
                &mut [],
                &mut [],
                stack,
                &records,
                records_base,
                &mut globals.hresult,
                |s, r, d, f, e| com.shadow_lock(heap, s, r, d, f, e),
            );
            lock_hresult = globals.hresult;
            heap.set_word(wrapper.wrapping_add(8), lock_result, 0x320ac);
            heap.blocks
                .get_mut(&texture)
                .unwrap()
                .copy_from_slice(&surface);
            // Move the *same* locked allocations out while the renderer heap
            // is used for matrix and point-buffer calls. No texel copy is made.
            if surface[27] != 0 {
                let address = surface[27];
                pixel_memory.blocks.insert(
                    address,
                    heap.blocks.remove(&address).expect("locked atlas pixels"),
                );
            }
            span_words = heap
                .blocks
                .remove(&surface[25])
                .expect("CShade texture spans");
            if surface[26] != 0 {
                let address = surface[24];
                points = (0..surface[26])
                    .map(|i| {
                        [
                            f32::from_bits(
                                heap.word(address.wrapping_add(i.wrapping_mul(8)), 0x10820),
                            ),
                            f32::from_bits(heap.word(
                                address.wrapping_add(i.wrapping_mul(8)).wrapping_add(4),
                                0x10820,
                            )),
                        ]
                    })
                    .collect();
            }
        } else {
            // Standalone reference callers have no CShade or DirectDraw owner.
            let len = SHADOW_ATLAS_PITCH * SHADOW_ATLAS_HEIGHT;
            standalone_pixels = vec![0_u8; len + 3];
            surface = [0; 34];
            records_base = 32;
            surface[9] = records_base;
            surface[10] = SHADOW_PAGE_COUNT as u32;
            surface[11] = surface_renderer;
            surface[12] = u32::MAX;
            surface[13] = 1;
            surface[22] = 4;
            surface[25] = 2;
            surface[30] = SHADOW_ATLAS_WIDTH as u32;
            surface[31] = SHADOW_ATLAS_HEIGHT as u32;
            surface[32] = 2;
            let mut local_records = vec![[0; 8]; SHADOW_PAGE_COUNT + 1];
            local_records[0][..4].copy_from_slice(&[
                0,
                0,
                SHADOW_ATLAS_WIDTH as u32,
                SHADOW_ATLAS_HEIGHT as u32,
            ]);
            for (slot, record) in local_records[1..].iter_mut().enumerate() {
                let ([x, y], size) = native_page_layout(slot);
                record[..4].copy_from_slice(&[
                    x as u32,
                    y as u32,
                    (x + size) as u32,
                    (y + size) as u32,
                ]);
            }
            records = local_records;
            rows::select(
                &mut surface,
                &mut [],
                &mut [],
                stack,
                &records,
                records_base,
                first_slot,
                0,
            );
            let mut last = 0;
            rows::lock(
                &mut surface,
                0,
                &mut [],
                &mut [],
                stack,
                &records,
                records_base,
                &mut last,
                |_, _, desc, _, _| {
                    desc[9] = 4;
                    desc[4] = SHADOW_ATLAS_PITCH as u32;
                    0
                },
            );
        }

        let mut local_spans;
        let spans: &mut [rows::Span] = if texture != 0 {
            span_words.as_chunks_mut::<6>().0
        } else {
            match cache.as_deref_mut() {
                Some(cache) => &mut cache.spans,
                None => {
                    local_spans = [EMPTY_SHADOW_SPAN; SHADOW_ATLAS_HEIGHT];
                    &mut local_spans
                }
            }
        };
        let pixels: &mut [u8] = if texture != 0 {
            if surface[27] == 0 {
                &mut []
            } else {
                pixel_memory.bytes_mut(surface[27], 0x107b0)
            }
        } else {
            let start = standalone_pixels.as_ptr().align_offset(4);
            &mut standalone_pixels[start..start + SHADOW_ATLAS_PITCH * SHADOW_ATLAS_HEIGHT]
        };
        let mut render_error = None;
        for (page, &(slot, _, _, caster, lod, projection)) in updated_pages.iter().enumerate() {
            if page != 0 {
                rows::select(
                    &mut surface,
                    spans,
                    pixels,
                    stack,
                    &records,
                    records_base,
                    slot as u32,
                    0,
                );
            }
            rows::clear(&surface, texture, pixels, 0, stack);
            if let Err(error) = rasterize_page_checked(
                &mut surface,
                spans,
                pixels,
                stack,
                &mut points,
                caster,
                lod,
                projection,
                renderer.as_mut(),
                mxcsr,
            ) {
                render_error = Some(error);
                break;
            }
            if scene.smooth_passes > 0 {
                rows::blur_surface(&mut surface, spans, pixels, scene.smooth_passes - 1, stack);
            }
        }
        let mut last_hresult = 0;
        let locked_address = surface[27];
        let pitch = surface[29] as usize;
        let mut unlock = false;
        if render_error.is_none() {
            rows::unlock(
                &mut surface,
                spans,
                pixels,
                stack,
                &mut last_hresult,
                |_, _, pixels| {
                    unlock = true;
                    for &(_, [x, y], size, _, _, _) in &updated_pages {
                        for row in y..y + size {
                            let texel = row * SHADOW_ATLAS_WIDTH + x;
                            let start = row * pitch + x * 2;
                            let source = &pixels[start..start + size * 2];
                            let destination = &mut frame.atlas_rgba8[texel * 4..(texel + size) * 4];
                            for (argb4444, rgba8) in
                                source.chunks_exact(2).zip(destination.chunks_exact_mut(4))
                            {
                                rgba8.copy_from_slice(&[0, 0, 0, (argb4444[1] >> 4) * 17]);
                            }
                        }
                    }
                    0
                },
            );
        }
        if let Some((_, heap, globals, com)) = renderer.as_mut() {
            // Restore the same allocations before DirectDraw Unlock. The
            // object keeps its locked pointer until the call returns.
            if locked_address != 0 {
                let words = pixel_memory
                    .blocks
                    .remove(&locked_address)
                    .expect("locked atlas pixels");
                assert!(heap.blocks.insert(locked_address, words).is_none());
            }
            assert!(heap.blocks.insert(surface[25], span_words).is_none());
            let mut locked_surface = surface;
            locked_surface[27] = locked_address;
            heap.blocks
                .get_mut(&texture)
                .unwrap()
                .copy_from_slice(&locked_surface);
            if render_error.is_some() {
                // The original faults before Ngi32 Unlock. Return only the
                // adapter's storage lease, keeping pending spans and fields.
                if locked_address != 0 && surface[13] != 0 {
                    com.shadow_abandon_lock(heap, surface[13]);
                }
            } else if unlock {
                globals.hresult = com.shadow_unlock(heap, surface[13], 0);
            }
            heap.blocks
                .get_mut(&texture)
                .unwrap()
                .copy_from_slice(&surface);
        }
        if let Some(error) = render_error {
            return Err(error);
        }
        // Lock copies the output pointer even on failure. With no pointer,
        // the native clear, projection and unlock paths do no pixel work.
        // Do not publish a fresh cached page for a surface we could not read.
        if texture != 0 && locked_address == 0 {
            return Err(ShadowError::SurfaceUnavailable(lock_hresult));
        }
        for (slot, origin, size, _, _, projection) in updated_pages {
            if let Some(cache) = cache.as_deref_mut() {
                cache.slots[slot]
                    .as_mut()
                    .expect("assigned page")
                    .projection = Some(projection);
                copy_shadow_page(&frame.atlas_rgba8, &mut cache.atlas_rgba8, origin, size);
            }
        }
    }

    for page in &pages {
        project_receivers(&mut frame, page, scene.receivers, scene.casters);
    }
    Ok((frame, visible_casters))
}

/// Returns the fixed native page layout, including unused slots.
#[cfg(test)]
fn native_shadow_pages() -> Vec<([u32; 2], u32)> {
    (0..SHADOW_PAGE_COUNT)
        .map(native_page_layout)
        .map(|(origin, size)| ([origin[0] as u32, origin[1] as u32], size as u32))
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct LightContribution {
    direction: [f32; 3],
    strength: f32,
}

fn select_light(caster: &ShadowCaster, lights: &[ShadowLight]) -> Option<LightContribution> {
    let center = caster.sphere.center;
    let radius = caster.sphere.radius;
    if caster.native_kind == 3 {
        for light in lights {
            if let ShadowLight::Directional {
                direction,
                rgb,
                active: true,
                flags,
            } = *light
            {
                if flags & SHADOW_PRIMARY_DIRECTIONAL_FLAG == 0 {
                    continue;
                }
                let direction = normalize([direction[0], direction[1], direction[2] - 0.3])?;
                let strength = length(rgb);
                if strength > 0.0 && strength.is_finite() {
                    return Some(LightContribution {
                        direction,
                        strength,
                    });
                }
            }
        }
        return None;
    }

    let mut direction_sum = [0.0; 3];
    let mut max_strength: f32 = 0.0;
    for light in lights {
        match *light {
            ShadowLight::Directional {
                direction,
                rgb,
                active: true,
                flags,
            } if flags & SHADOW_PRIMARY_DIRECTIONAL_FLAG != 0 => {
                let direction = [direction[0], direction[1], direction[2] - 0.3];
                let strength = length(rgb);
                if strength > 0.0 && strength.is_finite() {
                    direction_sum = add(direction_sum, direction);
                    max_strength = max_strength.max(strength);
                }
            }
            ShadowLight::Point {
                position,
                rgb,
                range,
                coefficients,
                active: true,
                flags,
            } if flags & 0x8000_0000 == 0 && range >= 10.0 => {
                let to_center = sub(center, position);
                let distance = length(to_center);
                if !(distance < range) || !distance.is_finite() {
                    continue;
                }
                let t = (range - distance) / range;
                let strength = length(rgb)
                    * (coefficients[0] + coefficients[1] * t + coefficients[2] * t * t)
                    * 1.5;
                if !(strength > 0.0) || !strength.is_finite() {
                    continue;
                }
                let Some(direction) = normalize(to_center) else {
                    continue;
                };
                let Some(direction) = normalize([direction[0], direction[1], -0.3]) else {
                    continue;
                };
                let contribution = (strength / 15.0 * range / (2.0 * radius)).min(2.0);
                direction_sum = add(direction_sum, scale(direction, contribution));
                max_strength = max_strength.max(strength);
            }
            _ => {}
        }
    }
    // The ordinary-object path retains the magnitude of the accumulated
    // vector; native uses it again in the receiver normal term.
    if length(direction_sum) <= 1.0e-6 || !length(direction_sum).is_finite() {
        return None;
    }
    Some(LightContribution {
        direction: direction_sum,
        strength: max_strength,
    })
}

fn make_projection(
    caster: &ShadowCaster,
    light: LightContribution,
    fade: f32,
) -> Result<ShadowProjection, ShadowError> {
    let center = caster.sphere.center;
    let radius = caster.sphere.radius;
    let light_direction =
        normalize(light.direction).ok_or(ShadowError::InvalidInput("light direction"))?;
    // Kind 3 arrives unit length.  Other kinds intentionally keep the
    // accumulated native vector magnitude in M.Z.
    let shadow_axis = scale(light.direction, -1.0);
    let mut axis = caster.world_axes[0];
    let mut best = f32::INFINITY;
    for candidate in caster.world_axes {
        let Some(candidate) = normalize(candidate) else {
            continue;
        };
        let score = dot(candidate, light_direction).abs();
        if score < best {
            best = score;
            axis = candidate;
        }
    }
    let mut u = normalize(cross(axis, shadow_axis));
    if u.is_none() {
        for candidate in identity_axes() {
            u = normalize(cross(candidate, shadow_axis));
            if u.is_some() {
                break;
            }
        }
    }
    let u = u.ok_or(ShadowError::InvalidInput("world axes"))?;
    let v = normalize(cross(shadow_axis, u)).ok_or(ShadowError::InvalidInput("shadow basis"))?;
    let x_column = scale(v, 2.0 * radius);
    let y_column = scale(u, -2.0 * radius);
    let z_column = shadow_axis;
    let world_from_shadow = matrix_from_columns(x_column, y_column, z_column, center);
    let shadow_from_world = inverse_shadow_matrix(v, u, shadow_axis, center, radius);
    Ok(ShadowProjection {
        world_from_shadow,
        shadow_from_world,
        shadow_axis,
        opacity: (fade * light.strength * 0.2).min(1.0),
        upper_distance: 4.0 * radius,
        lower_distance: -100.0,
        light_strength: light.strength,
    })
}

// Standalone camera input for Terrain.dll RVA 0x2b6b0.
fn projected_shadow_lod(
    stack: &mut X87Stack,
    si: u32,
    caster: &ShadowCaster,
    camera: ShadowCamera,
    settings: ShadowLodSettings,
) -> Result<u32, ShadowError> {
    let width = camera.viewport_width;
    if !width.is_finite()
        || width.fract() != 0.0
        || f64::from(width) < f64::from(i32::MIN)
        || f64::from(width) > f64::from(i32::MAX)
    {
        return Err(ShadowError::InvalidInput(
            "Terrain.dll RVA 0x2b6b0: viewport width is not an i32 pixel count",
        ));
    }
    let mut owner: Camera = [0; 0x1a4 / 4];
    owner[0] = 0x100665b4;
    owner[1] = 0x10066558;
    owner[0x10 / 4] = u32::MAX;
    owner[0x19c / 4] = 0x5ffe_f000;
    for (i, word) in [3, 7, 11]
        .into_iter()
        .zip(camera.position.map(f32::to_bits))
    {
        owner[0x60 / 4 + i] = word;
    }
    let mut component: BufferingCamera = [0; 0x2ac / 4];
    component[0] = 0x10066344;
    component[0x288 / 4] = 1;
    component[0x10 / 4..0x20 / 4].copy_from_slice(&[0, 0, width as i32 as u32, 0]);
    component[0x234 / 4] = camera.horizontal_fov.to_bits();
    let [x, y, z] = caster.sphere.center.map(f32::to_bits);
    let sphere = [x, y, z, caster.sphere.radius.to_bits()];
    let settings = [
        u32::from(settings.robot_min_lod),
        settings.robot_detail.to_bits(),
        u32::from(settings.building_min_lod),
        settings.building_detail.to_bits(),
    ];
    lod_2b6b0(
        stack,
        si,
        &mut owner,
        &component,
        si.wrapping_add(0x15e4),
        sphere,
        caster.native_kind,
        settings,
    )
    .map(|(eax, _, _, _)| eax)
    .map_err(ShadowError::InvalidInput)
}

/// Reads the selected page rectangle from the live Ngi32 texture's record table.
/// The output atlas uses the fixed 256x256, two-byte CShade texture contract.
pub fn shadow_texture_page(
    heap: &Heap,
    texture: u32,
    slot: usize,
) -> Result<([usize; 2], usize), ShadowError> {
    if heap.word(texture, 0x30b93) != fparkan_x87::ngi32::texture_object::LOCKABLE_VTABLE
        || heap.word(texture.wrapping_add(0x80), 0x30b93) != 2
        || slot >= heap.word(texture.wrapping_add(0x28), 0x30b93) as usize
    {
        return Err(ShadowError::InvalidInput(
            "Terrain.dll RVA 0x30b93: shadow texture layout",
        ));
    }
    let base = heap.word(texture.wrapping_add(0x24), 0x30b93);
    let record = base.wrapping_add((slot as u32 + 1).wrapping_mul(32));
    let [left, top, right, bottom] =
        std::array::from_fn(|i| heap.word(record.wrapping_add(i as u32 * 4), 0x10b80) as usize);
    let width = right.checked_sub(left);
    let height = bottom.checked_sub(top);
    match (width, height) {
        (Some(w), Some(h))
            if w != 0 && w == h && right <= SHADOW_ATLAS_WIDTH && bottom <= SHADOW_ATLAS_HEIGHT =>
        {
            Ok(([left, top], w))
        }
        _ => Err(ShadowError::InvalidInput(
            "Ngi32.dll RVA 0x10b80: shadow page rectangle",
        )),
    }
}

fn native_page_layout(index: usize) -> ([usize; 2], usize) {
    // This is the physical order emitted by Terrain's page allocator, not a
    // row-major packing approximation.  The non-monotonic order is observable
    // in the native page table and is part of the texture contract.
    const LARGE: [[usize; 2]; 12] = [
        [0, 0],
        [0, 64],
        [64, 64],
        [64, 0],
        [0, 128],
        [0, 192],
        [64, 192],
        [64, 128],
        [128, 0],
        [128, 64],
        [192, 64],
        [192, 0],
    ];
    const SMALL: [[usize; 2]; 16] = [
        [128, 128],
        [128, 160],
        [160, 160],
        [160, 128],
        [128, 192],
        [128, 224],
        [160, 224],
        [160, 192],
        [192, 192],
        [192, 224],
        [224, 224],
        [224, 192],
        [192, 128],
        [192, 160],
        [224, 160],
        [224, 128],
    ];
    if index < LARGE.len() {
        (LARGE[index], 64)
    } else {
        (SMALL[index - LARGE.len()], 32)
    }
}

fn copy_shadow_page(source: &[u8], destination: &mut [u8], origin: [usize; 2], size: usize) {
    for y in origin[1]..origin[1] + size {
        let start = (y * SHADOW_ATLAS_WIDTH + origin[0]) * 4;
        destination[start..start + size * 4].copy_from_slice(&source[start..start + size * 4]);
    }
}

// The Ngi32 projection buffer belongs to the lockable texture. The Vec
// contains the same projected coordinates while 0x10820 runs.
fn projection_allocation(
    surface: &mut rows::Surface,
    count: u32,
    points: &mut Vec<[f32; 2]>,
    renderer: Option<&mut ShadowRenderer<'_>>,
) -> u32 {
    let Some((shade, heap, _, com)) = renderer else {
        return 3;
    };
    if surface[0] != fparkan_x87::ngi32::texture_object::LOCKABLE_VTABLE {
        return 3;
    }
    if surface[13] != 0 && surface[27] != 0 && count > surface[26] {
        com.shadow_free(heap, surface[24], 0x10820);
        let address = com.shadow_alloc(heap, count.wrapping_mul(8), 0x10820);
        surface[24] = address;
        surface[26] = count;
        // The original stores both fields before calling its world getter,
        // including when allocation returns null (0x10866, 0x10869).
        let texture = heap.word(shade.wrapping_add(0x15e0), 0x30b93);
        heap.set_word(texture.wrapping_add(0x60), address, 0x10866);
        heap.set_word(texture.wrapping_add(0x68), count, 0x10869);
        points.clear();
        if address != 0 {
            points.resize(count as usize, [f32::from_bits(0xbaad_f00d); 2]);
        }
    }
    surface[24]
}

fn save_projection(
    surface: &rows::Surface,
    count: u32,
    points: &[[f32; 2]],
    renderer: Option<&mut ShadowRenderer<'_>>,
) {
    let Some((_, heap, _, _)) = renderer else {
        return;
    };
    if surface[0] != fparkan_x87::ngi32::texture_object::LOCKABLE_VTABLE
        || surface[13] == 0
        || surface[27] == 0
    {
        return;
    }
    for (i, point) in points.iter().take(count as usize).enumerate() {
        let address = surface[24].wrapping_add((i as u32).wrapping_mul(8));
        heap.set_word(address, point[0].to_bits(), 0x10820);
        heap.set_word(address.wrapping_add(4), point[1].to_bits(), 0x10820);
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn rasterize_page(
    surface: &mut rows::Surface,
    spans: &mut [rows::Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    points: &mut Vec<[f32; 2]>,
    caster: &ShadowCaster,
    lod: u32,
    projection: ShadowProjection,
    renderer: Option<&mut ShadowRenderer<'_>>,
    mxcsr: &mut u32,
) {
    rasterize_page_checked(
        surface, spans, pixels, stack, points, caster, lod, projection, renderer, mxcsr,
    )
    .unwrap();
}

// Terrain.dll RVA 0x30d81–0x30f60
#[allow(clippy::too_many_arguments)]
fn rasterize_page_checked(
    surface: &mut rows::Surface,
    spans: &mut [rows::Span],
    pixels: &mut [u8],
    stack: &mut X87Stack,
    points: &mut Vec<[f32; 2]>,
    caster: &ShadowCaster,
    lod: u32,
    projection: ShadowProjection,
    mut renderer: Option<&mut ShadowRenderer<'_>>,
    mxcsr: &mut u32,
) -> Result<(), ShadowError> {
    if let Some(nodes) = &caster.nodes {
        // Ngi32.dll RVA 0x1d9a0 tests the source alignment before dispatching
        // to 0x1dac0. Keep the original alignment in the local matrix views.
        #[repr(align(16))]
        struct MatrixStorage([f32; 19]);

        let matrix_offset = |address: u32| {
            if address.is_multiple_of(4) {
                ((address & 15) / 4) as usize
            } else {
                1
            }
        };
        let projection_va = renderer
            .as_deref()
            .map_or(0, |(shade, _, _, _)| shade.wrapping_add(0xce8));
        let left_offset = matrix_offset(projection_va);
        let mut shadow_storage = MatrixStorage([0.0; 19]);
        shadow_storage.0[left_offset..left_offset + 16]
            .copy_from_slice(&projection.shadow_from_world);
        let shadow_from_world: &[f32; 16] = shadow_storage.0[left_offset..left_offset + 16]
            .try_into()
            .unwrap();
        for node in nodes {
            for batch in node
                .batches
                .iter()
                .filter(|batch| u32::from(batch.lod) == lod)
            {
                let matrix = node.unscaled_world_from_local.map(f32::to_bits);
                let scale = node.scale.map(f32::to_bits);
                let sw = stack.status;
                let tags = stack.tags;
                let (raw, local) = scale_shadow_matrix_30d00(stack, matrix, scale);
                static TRACE_SCALE: std::sync::Once = std::sync::Once::new();
                TRACE_SCALE.call_once(|| {
                    if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                        == Some(std::ffi::OsStr::new("1"))
                    {
                        eprintln!(
                            "ngi32_coverage terrain_shadow_scale matrix={matrix:08x?} scale={scale:08x?} sw={sw:04x} tags={tags:04x} out={raw:08x?} local={local:08x?} sw_out={:04x} tags_out={:04x}",
                            stack.status, stack.tags
                        );
                    }
                });
                let mut setter = 0;
                if let Some((shade, heap, globals, com)) = renderer.as_deref_mut() {
                    // Terrain.dll @0x30f03, the CShade interface at shade+4.
                    let address = shade.wrapping_add(0xc9c);
                    assert!(
                        *shade != 0 && heap.mapped(address) && heap.mapped(address.wrapping_add(3)),
                        "Terrain.dll RVA 0x30f03: missing CShade renderer word"
                    );
                    setter = heap.word(address, 0x30f03);
                    assert!(
                        heap.blocks.get(&setter).is_some_and(|words| {
                            setter != 0
                                && words.len() == RENDERER_BYTES as usize / 4
                                && words[0] == RENDERER_VTABLE
                        }),
                        "Terrain.dll RVA 0x30f29: invalid renderer {setter:#x}"
                    );
                    set_world_8090(
                        renderer_mut(heap, setter),
                        setter,
                        globals,
                        *com,
                        stack,
                        Some(raw),
                    );
                }
                let allocation = projection_allocation(
                    surface,
                    batch.positions.len() as u32,
                    points,
                    renderer.as_deref_mut(),
                );
                let sw = stack.status;
                let tags = stack.tags;
                let mx_in = *mxcsr;
                let heap = renderer.as_deref().map(|(_, heap, _, _)| &**heap);
                let mut world_from_local = MatrixStorage([0.0; 19]);
                if heap.is_none() {
                    world_from_local.0[..16].copy_from_slice(&raw.map(f32::from_bits));
                }
                let mut getter_state = None;
                let observed = &mut getter_state;
                let world = &mut world_from_local.0;
                // Terrain.dll RVA 0x30f60 -> Ngi32.dll RVAs 0x10820 and 0x8660.
                project_with_world_checked(
                    surface,
                    spans,
                    pixels,
                    stack,
                    points,
                    allocation,
                    0xff00_0000,
                    shadow_from_world,
                    move |getter| {
                        if let Some(heap) = heap {
                            assert!(
                                heap.blocks.get(&getter).is_some_and(|words| {
                                    getter != 0
                                        && words.len() == RENDERER_BYTES as usize / 4
                                        && words[0] == RENDERER_VTABLE
                                }),
                                "Ngi32.dll RVA 0x10872: invalid surface renderer {getter:#x}"
                            );
                            let r = renderer_ref(heap, getter);
                            let flag = r[0x890 / 4];
                            let pointer = world_matrix(flag, r[0x7f0 / 4]);
                            *observed = Some((getter, flag, pointer));
                            if pointer == 0 {
                                return None;
                            }
                            let start = matrix_offset(pointer);
                            let matrix: &mut [f32; 16] =
                                (&mut world[start..start + 16]).try_into().unwrap();
                            let offset = pointer.wrapping_sub(getter);
                            if offset <= RENDERER_BYTES - 64 && offset.is_multiple_of(4) {
                                let index = (offset / 4) as usize;
                                let words: &[u32; 16] = r[index..index + 16].try_into().unwrap();
                                *matrix = words.map(f32::from_bits);
                            } else {
                                *matrix = std::array::from_fn(|i| {
                                    let address = pointer.wrapping_add(i as u32 * 4);
                                    let word = if pointer.is_multiple_of(4)
                                        && (offset > RENDERER_BYTES - 64
                                            || offset.is_multiple_of(4))
                                    {
                                        heap.word(address, 0x10888)
                                    } else {
                                        u32::from_le_bytes(std::array::from_fn(|j| {
                                            heap.byte(address.wrapping_add(j as u32), 0x10888)
                                        }))
                                    };
                                    f32::from_bits(word)
                                });
                            }
                            Some(&*matrix)
                        } else {
                            Some(world[..16].try_into().unwrap())
                        }
                    },
                    mxcsr,
                    |offset| batch.positions[(offset / 12) as usize],
                    12,
                    batch.positions.len() as u32,
                    &batch.indices,
                    batch.indices.len() as u32,
                )
                .map_err(|fault| ShadowError::ProjectionWriteFault(fault.vertex))?;
                save_projection(
                    surface,
                    batch.positions.len() as u32,
                    points,
                    renderer.as_deref_mut(),
                );
                if let Some((getter, flag, ptr)) = getter_state {
                    if ptr != 0 && batch.positions.len() >= 3 && points.len() >= 3 {
                        static TRACE_WORLD: std::sync::Once = std::sync::Once::new();
                        TRACE_WORLD.call_once(|| {
                            if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
                                != Some(std::ffi::OsStr::new("1"))
                            {
                                return;
                            }
                            let start = matrix_offset(ptr);
                            let saved = std::array::from_fn::<_, 16, _>(|i| world_from_local.0[start + i].to_bits());
                            let size = [surface[30], surface[31]];
                            let proj = shadow_from_world.map(f32::to_bits);
                            let xyz = std::array::from_fn::<_, 9, _>(|i| {
                                batch.positions[i / 3][i % 3].to_bits()
                            });
                            let xy = std::array::from_fn::<_, 6, _>(|i| points[i / 2][i % 2].to_bits());
                            eprintln!(
                                "ngi32_coverage terrain_shadow_world setter={setter:08x} getter={getter:08x} \
                                 flag={flag:08x} ptr={ptr:08x} projection_va={projection_va:08x} saved={saved:08x?} sw={sw:04x} tags={tags:04x} \
                                 mx_in={mx_in:08x} mx_out={:08x} size={size:08x?} proj={proj:08x?} xyz={xyz:08x?} xy={xy:08x?}",
                                *mxcsr
                            );
                        });
                    }
                }
            }
        }
        return Ok(());
    }

    for triangle in &caster.triangles {
        // World-space positions already include the pose and use a zero world-matrix flag.
        let allocation = projection_allocation(surface, 3, points, renderer.as_deref_mut());
        project_with_world_checked(
            surface,
            spans,
            pixels,
            stack,
            points,
            allocation,
            0xff00_0000,
            &projection.shadow_from_world,
            |_| None,
            mxcsr,
            |offset| triangle.positions[(offset / 12) as usize],
            12,
            3,
            &[0, 1, 2],
            3,
        )
        .map_err(|fault| ShadowError::ProjectionWriteFault(fault.vertex))?;
        save_projection(surface, 3, points, renderer.as_deref_mut());
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct ClipVertex {
    position: [f32; 3],
    uv: [f32; 2],
}

fn project_receivers(
    frame: &mut ShadowFrame,
    page: &ShadowPage,
    receivers: &[ShadowTriangle],
    casters: &[ShadowCaster],
) {
    let Some(caster) = casters.iter().find(|caster| caster.id == page.caster) else {
        return;
    };
    // Kind-4 small actors select the four-ray receiver path once for the
    // caster.  The native query descriptor is compact 0x8008, but Landscape
    // expands it to full face flags 0x00200020 before filtering triangles;
    // all other casters use the ordinary full 0x2000 exclusion bit.
    let ray_path = caster.native_kind == 4 && caster.sphere.radius < 10.0;
    let ray_fade = ray_path.then(|| four_ray_fade(page, receivers));
    for receiver in receivers {
        let use_rays = ray_path && receiver.mask & SHADOW_FOUR_RAY_MASK == 0;
        let use_general = !ray_path && receiver.mask & SHADOW_RECEIVER_MASK == 0;
        if !use_rays && !use_general {
            continue;
        }
        // Reject collapsed geometry even when the caller supplied a valid fallback normal.
        let Some(geometric_normal) = geometric_triangle_normal(receiver.positions) else {
            continue;
        };
        let normal = normalize(receiver.normal).unwrap_or(geometric_normal);
        let normal_term = dot(page.projection.shadow_axis, normal);
        if normal_term <= 0.0 || !normal_term.is_finite() {
            continue;
        }

        let plane_distance = dot(normal, receiver.positions[0]);
        let corners = shadow_quad(&page.projection);
        let mut projected = Vec::with_capacity(4);
        for (upper, lower, uv) in corners.iter() {
            let delta = sub(*lower, *upper);
            if dot(normal, delta) >= SHADOW_PROJECTION_EPSILON {
                projected.clear();
                break;
            }
            let upper_distance = dot(normal, *upper) - plane_distance;
            let lower_distance = dot(normal, *lower) - plane_distance;
            if upper_distance < 0.0 || lower_distance >= 0.0 {
                projected.clear();
                break;
            }
            let denominator = upper_distance - lower_distance;
            if denominator <= SHADOW_CLIP_EPSILON {
                projected.clear();
                break;
            }
            let t = (upper_distance / denominator).clamp(0.0, 1.0);
            projected.push(ClipVertex {
                position: lerp(*upper, *lower, t),
                uv: *uv,
            });
        }
        if projected.len() != 4 {
            continue;
        }

        // Terrain's receiver routine clips the projected four-corner quad
        // against the three receiver edge planes.  Keeping UV with the point
        // makes the later fan exactly the native interpolated quad.
        for edge in 0..3 {
            let a = receiver.positions[edge];
            let b = receiver.positions[(edge + 1) % 3];
            projected = clip_polygon(projected, |vertex| {
                dot(cross(sub(b, a), sub(vertex.position, a)), normal)
            });
        }
        projected.truncate(9);
        if projected.len() < 3 {
            continue;
        }
        let opacity = if use_rays {
            (ray_fade.unwrap_or(0.0) * page.projection.light_strength * 0.2).min(1.0)
        } else {
            page.projection.opacity
        };
        let alpha = opacity * normal_term.sqrt();
        if alpha <= 0.0 || !alpha.is_finite() {
            continue;
        }
        let start = frame.vertices.len() as u32;
        for vertex in &projected {
            frame.vertices.push(ShadowVertex {
                position: vertex.position,
                uv: [
                    (page.origin[0] as f32 + vertex.uv[0] * page.size as f32)
                        / SHADOW_ATLAS_WIDTH as f32,
                    (page.origin[1] as f32 + vertex.uv[1] * page.size as f32)
                        / SHADOW_ATLAS_HEIGHT as f32,
                ],
                alpha,
                normal,
            });
        }
        for index in 1..projected.len() - 1 {
            frame.indices.extend_from_slice(&[
                start,
                start + index as u32,
                start + index as u32 + 1,
            ]);
        }
    }
}

fn shadow_quad(projection: &ShadowProjection) -> [([f32; 3], [f32; 3], [f32; 2]); 4] {
    let uv_max = SHADOW_QUAD_UV_MAX;
    let corners = [[0.0, 0.0], [uv_max, 0.0], [uv_max, uv_max], [0.0, uv_max]];
    corners.map(|corner| {
        let local = [corner[0] - 0.5, corner[1] - 0.5];
        let uv = corner;
        (
            transform_point(
                projection.world_from_shadow,
                [local[0], local[1], projection.upper_distance],
            ),
            transform_point(
                projection.world_from_shadow,
                [local[0], local[1], projection.lower_distance],
            ),
            uv,
        )
    })
}

/// Casts the four native shadow-quad segments against receiver query
/// triangles.  A miss contributes nothing; the native average divides by the
/// number of successful ray hits rather than by four.
fn four_ray_fade(page: &ShadowPage, receivers: &[ShadowTriangle]) -> f32 {
    let corners = shadow_quad(&page.projection);
    let mut sum = 0.0;
    let mut hits = 0_u32;
    for (upper, lower, _) in corners {
        let delta = sub(lower, upper);
        let mut nearest = f32::INFINITY;
        for receiver in receivers {
            if receiver.mask & SHADOW_FOUR_RAY_MASK != 0 {
                continue;
            }
            if let Some(parameter) = segment_triangle_parameter(upper, delta, receiver) {
                let hit = add(upper, scale(delta, parameter));
                let offset = sub(hit, upper);
                let distance_squared = dot(offset, offset);
                nearest = nearest.min(distance_squared);
            }
        }
        if nearest.is_finite() {
            sum += (1.0 - nearest * 0.0001).clamp(0.0, 1.0);
            hits += 1;
        }
    }
    if hits == 0 {
        0.0
    } else {
        sum / hits as f32
    }
}

fn segment_triangle_parameter(
    origin: [f32; 3],
    delta: [f32; 3],
    triangle: &ShadowTriangle,
) -> Option<f32> {
    let edge1 = sub(triangle.positions[1], triangle.positions[0]);
    let edge2 = sub(triangle.positions[2], triangle.positions[0]);
    let p = cross(delta, edge2);
    let determinant = dot(edge1, p);
    if determinant.abs() <= SHADOW_CLIP_EPSILON {
        return None;
    }
    let inverse = 1.0 / determinant;
    let tvec = sub(origin, triangle.positions[0]);
    let u = dot(tvec, p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(tvec, edge1);
    let v = dot(delta, q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let parameter = dot(edge2, q) * inverse;
    (parameter >= 0.0 && parameter <= 1.0).then_some(parameter)
}

fn clip_polygon<F>(polygon: Vec<ClipVertex>, signed_distance: F) -> Vec<ClipVertex>
where
    F: Fn(ClipVertex) -> f32,
{
    if polygon.is_empty() {
        return polygon;
    }
    let mut output = Vec::with_capacity(polygon.len() + 1);
    let mut previous = *polygon.last().expect("non-empty polygon");
    let mut previous_distance = signed_distance(previous);
    for &current in &polygon {
        let current_distance = signed_distance(current);
        let previous_inside = previous_distance >= 0.0;
        let current_inside = current_distance >= 0.0;
        if previous_inside != current_inside {
            let denominator = previous_distance - current_distance;
            let t = if denominator.abs() > SHADOW_CLIP_EPSILON {
                previous_distance / denominator
            } else {
                0.0
            };
            output.push(interpolate_clip(previous, current, t));
        }
        if current_inside {
            output.push(current);
        }
        previous = current;
        previous_distance = current_distance;
    }
    output
}

fn interpolate_clip(a: ClipVertex, b: ClipVertex, t: f32) -> ClipVertex {
    ClipVertex {
        position: lerp(a.position, b.position, t),
        uv: [
            a.uv[0] + (b.uv[0] - a.uv[0]) * t,
            a.uv[1] + (b.uv[1] - a.uv[1]) * t,
        ],
    }
}

fn validate_caster(caster: &ShadowCaster) -> Result<(), ShadowError> {
    if !caster.sphere.radius.is_finite() || caster.sphere.radius <= 0.0 {
        return Err(ShadowError::InvalidInput("caster radius"));
    }
    if !caster.sphere.center.iter().all(|value| value.is_finite())
        || !caster
            .world_axes
            .iter()
            .flatten()
            .all(|value| value.is_finite())
    {
        return Err(ShadowError::InvalidInput("caster transform"));
    }
    if let Some(nodes) = &caster.nodes {
        for node in nodes {
            if !node
                .unscaled_world_from_local
                .iter()
                .all(|value| value.is_finite())
            {
                return Err(ShadowError::InvalidInput(
                    "Ngi32.dll RVA 0x1dac0: non-finite shadow node matrix",
                ));
            }
            if !node.scale.iter().all(|value| value.is_finite()) {
                return Err(ShadowError::InvalidInput(
                    "Terrain.dll RVA 0x30db9: non-finite shadow node scale",
                ));
            }
            for batch in node.batches.iter() {
                if u32::try_from(batch.positions.len()).is_err()
                    || u32::try_from(batch.indices.len()).is_err()
                {
                    return Err(ShadowError::InvalidInput(
                        "Ngi32.dll RVA 0x10820: shadow batch count exceeds u32",
                    ));
                }
                if !batch
                    .positions
                    .iter()
                    .flatten()
                    .all(|value| value.is_finite())
                {
                    return Err(ShadowError::InvalidInput(
                        "Ngi32.dll RVA 0x10820: non-finite shadow batch position",
                    ));
                }
                if !batch.indices.len().is_multiple_of(3)
                    || batch
                        .indices
                        .iter()
                        .any(|&index| usize::from(index) >= batch.positions.len())
                {
                    return Err(ShadowError::InvalidInput(
                        "Ngi32.dll RVA 0x10820: invalid shadow batch triangle indices",
                    ));
                }
            }
        }
    } else {
        for triangle in &caster.triangles {
            validate_triangle(triangle, "caster")?;
        }
    }
    Ok(())
}

fn validate_triangle(triangle: &ShadowTriangle, field: &'static str) -> Result<(), ShadowError> {
    if !triangle
        .positions
        .iter()
        .flatten()
        .all(|value| value.is_finite())
        || !triangle.normal.iter().all(|value| value.is_finite())
    {
        return Err(ShadowError::InvalidInput(field));
    }
    Ok(())
}

fn geometric_triangle_normal(positions: [[f32; 3]; 3]) -> Option<[f32; 3]> {
    let a = positions[0].map(f64::from);
    let b = positions[1].map(f64::from);
    let c = positions[2].map(f64::from);
    let ab = std::array::from_fn::<_, 3, _>(|axis| b[axis] - a[axis]);
    let ac = std::array::from_fn::<_, 3, _>(|axis| c[axis] - a[axis]);
    let cross = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length_squared = cross.iter().map(|value| value * value).sum::<f64>();
    if !length_squared.is_finite() || length_squared == 0.0 {
        return None;
    }
    let length = length_squared.sqrt();
    Some(cross.map(|value| (value / length) as f32))
}

fn validate_light(light: &ShadowLight) -> Result<(), ShadowError> {
    match *light {
        ShadowLight::Directional { direction, rgb, .. }
            if direction.iter().all(|value| value.is_finite())
                && rgb.iter().all(|value| value.is_finite()) =>
        {
            Ok(())
        }
        ShadowLight::Point {
            position,
            rgb,
            range,
            coefficients,
            ..
        } if position.iter().all(|value| value.is_finite())
            && rgb.iter().all(|value| value.is_finite())
            && range.is_finite()
            && coefficients.iter().all(|value| value.is_finite()) =>
        {
            Ok(())
        }
        _ => Err(ShadowError::InvalidInput("light")),
    }
}

fn matrix_from_columns(x: [f32; 3], y: [f32; 3], z: [f32; 3], translation: [f32; 3]) -> [f32; 16] {
    [
        x[0],
        y[0],
        z[0],
        translation[0],
        x[1],
        y[1],
        z[1],
        translation[1],
        x[2],
        y[2],
        z[2],
        translation[2],
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

fn inverse_shadow_matrix(
    v: [f32; 3],
    u: [f32; 3],
    shadow_axis: [f32; 3],
    center: [f32; 3],
    radius: f32,
) -> [f32; 16] {
    let x_scale = scale(v, 1.0 / (2.0 * radius));
    let y_scale = scale(u, -1.0 / (2.0 * radius));
    let z_scale = scale(shadow_axis, 1.0 / dot(shadow_axis, shadow_axis));
    [
        x_scale[0],
        x_scale[1],
        x_scale[2],
        -dot(x_scale, center),
        y_scale[0],
        y_scale[1],
        y_scale[2],
        -dot(y_scale, center),
        z_scale[0],
        z_scale[1],
        z_scale[2],
        -dot(z_scale, center),
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

fn transform_point(matrix: [f32; 16], point: [f32; 3]) -> [f32; 3] {
    [
        matrix[0] * point[0] + matrix[1] * point[1] + matrix[2] * point[2] + matrix[3],
        matrix[4] * point[0] + matrix[5] * point[1] + matrix[6] * point[2] + matrix[7],
        matrix[8] * point[0] + matrix[9] * point[1] + matrix[10] * point[2] + matrix[11],
    ]
}

fn identity_axes() -> [[f32; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f32; 3], scalar: f32) -> [f32; 3] {
    [a[0] * scalar, a[1] * scalar, a[2] * scalar]
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    add(a, scale(sub(b, a), t))
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

fn normalize(a: [f32; 3]) -> Option<[f32; 3]> {
    let length = length(a);
    (length > 1.0e-6 && length.is_finite()).then(|| scale(a, 1.0 / length))
}

#[cfg(test)]
mod tests {
    use super::*;

    mod world;

    #[test]
    fn native_layout_has_twelve_large_and_sixteen_small_pages() {
        let pages = native_shadow_pages();
        assert_eq!(pages.len(), 28);
        assert_eq!(
            pages[..12].iter().map(|(_, size)| *size).sum::<u32>(),
            12 * 64
        );
        assert!(pages[..12].iter().all(|(_, size)| *size == 64));
        assert!(pages[12..].iter().all(|(_, size)| *size == 32));
        assert_eq!(
            pages.iter().map(|(origin, _)| *origin).collect::<Vec<_>>(),
            vec![
                [0, 0],
                [0, 64],
                [64, 64],
                [64, 0],
                [0, 128],
                [0, 192],
                [64, 192],
                [64, 128],
                [128, 0],
                [128, 64],
                [192, 64],
                [192, 0],
                [128, 128],
                [128, 160],
                [160, 160],
                [160, 128],
                [128, 192],
                [128, 224],
                [160, 224],
                [160, 192],
                [192, 192],
                [192, 224],
                [224, 224],
                [224, 192],
                [192, 128],
                [192, 160],
                [224, 160],
                [224, 128],
            ]
        );
    }

    #[test]
    fn directional_shadow_raster_and_receiver_projection_are_concrete() {
        let caster_triangle = triangle([[-1.0, -1.0, 0.0], [0.0, 1.0, 0.0], [1.0, -1.0, 0.0]], 0);
        let caster = caster(7, 2.0, 1, vec![caster_triangle]);
        let receiver = triangle([[-1.0, -1.0, 1.0], [0.0, 1.0, 1.0], [1.0, -1.0, 1.0]], 0);
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0, 1.0, 1.0],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let frame = build_shadow_frame(ShadowScene {
            lights: &[light],
            casters: &[caster],
            receivers: &[receiver],
            fade: 1.0,
            smooth_passes: 0,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .expect("shadow frame");
        assert_eq!(frame.atlas_rgba8.len(), 256 * 256 * 4);
        assert!(frame.atlas_rgba8.chunks_exact(4).any(|rgba| rgba[3] == 255));
        assert!(!frame.vertices.is_empty());
        assert_eq!(frame.indices.len() % 3, 0);
        assert!(frame.vertices.iter().all(|vertex| vertex.alpha > 0.0));
    }

    #[test]
    fn point_light_range_and_native_flags_gate_pages() {
        let caster = caster(1, 1.0, 1, Vec::new());
        let inactive = ShadowLight::Point {
            position: [0.0, 0.0, -1.0],
            rgb: [1.0; 3],
            range: 20.0,
            coefficients: [1.0, 0.0, 0.0],
            active: true,
            flags: 0x8000_0000,
        };
        let frame = build_shadow_frame(ShadowScene {
            lights: &[inactive],
            casters: &[caster],
            receivers: &[],
            fade: 1.0,
            smooth_passes: 0,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .expect("valid empty frame");
        assert!(frame.atlas_rgba8.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn ordinary_directional_uses_primary_raw_direction_and_max_strength_only() {
        let caster = caster(1, 1.0, 1, Vec::new());
        let lights = [
            ShadowLight::Directional {
                direction: [2.0, 0.0, 4.0],
                rgb: [0.0, 0.0, 3.0],
                active: true,
                flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
            },
            ShadowLight::Directional {
                direction: [100.0, 0.0, 100.0],
                rgb: [100.0; 3],
                active: true,
                flags: 0x1000_0000,
            },
        ];
        let contribution = select_light(&caster, &lights).expect("primary directional");
        assert_eq!(contribution.direction, [2.0, 0.0, 3.7]);
        assert!((contribution.strength - 3.0).abs() < 1.0e-6);
    }

    #[test]
    fn point_direction_overwrites_normalized_z_before_second_normalize() {
        let caster = caster(1, 1.0, 1, Vec::new());
        let light = ShadowLight::Point {
            position: [0.0, 0.0, -5.0],
            rgb: [1.0; 3],
            range: 20.0,
            coefficients: [1.0, 0.0, 0.0],
            active: true,
            flags: 0,
        };
        let contribution = select_light(&caster, &[light]).expect("point light");
        let expected_strength = 3.0_f32.sqrt() * 1.5;
        let expected_contribution = expected_strength / 15.0 * 20.0 / 2.0;
        assert!((contribution.direction[2] + expected_contribution).abs() < 1.0e-6);
        assert!(contribution.direction[0].abs() < 1.0e-6);
        assert!((contribution.strength - expected_strength).abs() < 1.0e-6);
    }

    #[test]
    fn four_ray_fade_averages_successes_and_zeroes_all_misses() {
        let caster = caster(1, 1.0, 4, Vec::new());
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let projection = make_projection(
            &caster,
            select_light(&caster, &[light]).expect("light"),
            1.0,
        )
        .expect("projection");
        let page = ShadowPage {
            origin: [0, 0],
            size: 64,
            caster: 1,
            projection,
        };
        let partial = triangle([[-1.0, 1.0, 1.0], [0.98, 1.0, 1.0], [-1.0, -0.98, 1.0]], 0);
        let fade = four_ray_fade(&page, &[partial]);
        assert!(
            fade > 0.9,
            "three successful rays must not be divided by four"
        );
        let fifty_world_units = triangle(
            [
                [-100.0, -100.0, 47.2],
                [100.0, -100.0, 47.2],
                [0.0, 100.0, 47.2],
            ],
            0,
        );
        let fade_at_fifty = four_ray_fade(&page, &[fifty_world_units]);
        assert!(
            (fade_at_fifty - 0.75).abs() < 1.0e-6,
            "fade at 50 world units: {fade_at_fifty}"
        );
        let miss = triangle([[10.0, 10.0, 1.0], [11.0, 10.0, 1.0], [10.0, 11.0, 1.0]], 0);
        assert_eq!(four_ray_fade(&page, &[miss]), 0.0);
        let excluded = triangle(
            [[-1.0, 1.0, 1.0], [0.98, 1.0, 1.0], [-1.0, -0.98, 1.0]],
            SHADOW_FOUR_RAY_MASK,
        );
        assert_eq!(four_ray_fade(&page, &[excluded]), 0.0);
    }

    #[test]
    fn ordinary_alpha_keeps_native_hdr_normal_term_after_opacity_clamp() {
        let caster = caster(1, 1.0, 1, Vec::new());
        let receiver = triangle([[-1.0, -1.0, 1.0], [0.0, 1.0, 1.0], [1.0, -1.0, 1.0]], 0);
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 10.0],
            rgb: [100.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let frame = build_shadow_frame(ShadowScene {
            lights: &[light],
            casters: &[caster],
            receivers: &[receiver],
            fade: 1.0,
            smooth_passes: 0,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .expect("HDR shadow frame");
        assert!(frame.vertices.iter().any(|vertex| vertex.alpha > 1.0));
    }

    #[test]
    fn smoothing_uses_nibble_quantization() {
        let caster_triangle = triangle([[-1.0, -1.0, 0.0], [0.0, 1.0, 0.0], [1.0, -1.0, 0.0]], 0);
        let caster = caster(1, 2.0, 1, vec![caster_triangle]);
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let frame = build_shadow_frame(ShadowScene {
            lights: &[light],
            casters: &[caster],
            receivers: &[],
            fade: 1.0,
            smooth_passes: 2,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .expect("smooth frame");
        assert!(frame
            .atlas_rgba8
            .chunks_exact(4)
            .any(|rgba| rgba[3] > 0 && rgba[3] < 255 && rgba[3] % 17 == 0));
    }

    #[test]
    fn projected_page_keeps_the_x87_sum_before_winding() {
        let mesh = triangle(
            [[16777216.0, -16777216.0, 1.0], [-0.75, 0.0, 1.0], [0.0; 3]],
            0,
        );
        let building = caster(1, 1.0, 3, vec![mesh]);
        let mut projection = ShadowProjection {
            world_from_shadow: [0.0; 16],
            shadow_from_world: [0.0; 16],
            shadow_axis: [0.0; 3],
            opacity: 1.0,
            upper_distance: 0.0,
            lower_distance: 0.0,
            light_strength: 1.0,
        };
        projection.shadow_from_world[..8]
            .copy_from_slice(&[1.0, 1.0, 1.0, 0.0, 0.0, 0.0, -0.5, 0.0]);
        let mut surface = [0; 34];
        surface[13] = 1;
        surface[27..33].copy_from_slice(&[4, 0, 64, 32, 32, 2]);
        let mut spans = [EMPTY_SHADOW_SPAN; 32];
        let mut points = Vec::new();
        let mut stack = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        rasterize_page(
            &mut surface,
            &mut spans,
            &mut [0; 2048],
            &mut stack,
            &mut points,
            &building,
            0,
            projection,
            None,
            &mut 0x1f80,
        );
        // GOG Ngi32.dll RVA 0x10820. X + Y + Z gives 48 and culls the triangle.
        assert_eq!(points, [[16.0, 0.0], [24.0, 0.0], [16.0, 16.0]]);
        assert_eq!(stack.status, 0x122);
        for (row, right) in spans.iter().zip([
            24, 23, 23, 22, 22, 21, 21, 20, 20, 19, 19, 18, 18, 17, 17, 16,
        ]) {
            assert_eq!(&row[..3], &[16, right, 0xf000]);
        }
        assert_eq!(spans[16..], [EMPTY_SHADOW_SPAN; 16]);
    }

    #[test]
    fn projected_page_keeps_local_batch_points_for_the_selected_lod() {
        // AutoDemo tick 2, Terrain.dll RVA 0x30f60, r_l_01.msh batch 31.
        let projection = ShadowProjection {
            world_from_shadow: [0.0; 16],
            shadow_from_world: [
                0xba4f185b, 0xbd41a613, 0xbe328aff, 0x42190f79, 0x3e38f74d, 0xbb45cf3c, 0xaeb90485,
                0xc2a84bd4, 0xbc7f1785, 0xbf6e8773, 0x3e816422, 0x443b276a, 0, 0, 0, 0x3f800000,
            ]
            .map(f32::from_bits),
            shadow_axis: [0.0; 3],
            opacity: 1.0,
            upper_distance: 0.0,
            lower_distance: 0.0,
            light_strength: 1.0,
        };
        let world_from_local = [
            0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0,
            0x3f800000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
        ]
        .map(f32::from_bits);
        let positions = [
            [0x3e2b0156, 0x3de88de2, 0xbd4df627],
            [0x3e2b0157, 0x3e90c70d, 0x3bf7fdf0],
            [0x3e6eb826, 0xbe430c49, 0x3bf83cf3],
            [0x3e6eb826, 0xbe430c49, 0x3bf83cf3],
        ]
        .map(|point| point.map(f32::from_bits));
        let world_triangle = triangle(
            [
                [475.0, 793.0, 2.0],
                [475.0, 799.0, 2.0],
                [481.0, 793.0, 2.0],
            ],
            0,
        );
        let mut actor = caster(1, 1.0, 4, vec![world_triangle]);
        actor.nodes = Some(vec![ShadowNode {
            component_index: 0,
            node_index: 0,
            unscaled_world_from_local: world_from_local,
            scale: [1.0; 3],
            batches: Arc::from([
                ShadowBatch {
                    lod: 1,
                    positions: positions.to_vec(),
                    indices: vec![0, 1, 2],
                },
                ShadowBatch {
                    lod: 0,
                    positions: vec![[0.0; 3], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
                    indices: vec![0, 1, 2],
                },
            ]),
        }]);
        validate_caster(&actor).expect("valid indexed caster");
        let mut surface = [0; 34];
        surface[13] = 1;
        surface[27..33].copy_from_slice(&[4, 0, 128, 64, 64, 2]);
        let mut spans = [EMPTY_SHADOW_SPAN; 64];
        let mut pixels = [0; 64 * 64 * 2];
        let mut points = Vec::new();
        let mut stack = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        rasterize_page(
            &mut surface,
            &mut spans,
            &mut pixels,
            &mut stack,
            &mut points,
            &actor,
            1,
            projection,
            None,
            &mut 0x1f80,
        );
        // The fourth point is projected even though it does not appear in the index stream.
        let expected = [
            [0x41fa6ab2, 0x41f11c52],
            [0x41f92e35, 0x41f58d71],
            [0x41eea5ef, 0x41e343d4],
            [0x41eea5ef, 0x41e343d4],
        ];
        assert_eq!(points.len(), expected.len());
        for (point, bits) in points.iter().zip(expected) {
            assert_eq!(point.map(f32::to_bits), bits);
        }

        actor.nodes = Some(Vec::new());
        points.clear();
        surface[26] = 0;
        rasterize_page(
            &mut surface,
            &mut spans,
            &mut pixels,
            &mut stack,
            &mut points,
            &actor,
            1,
            projection,
            None,
            &mut 0x1f80,
        );
        assert!(points.is_empty());
    }

    #[test]
    fn projected_page_scales_each_selected_batch_on_the_projection_stack() {
        // GOG Terrain.dll 0x30d00 and Ngi32.dll 0x10820.
        // s7k1-world.txt D d 0 0 1 5 2 3 1 1.
        let projection = ShadowProjection {
            world_from_shadow: [0.0; 16],
            shadow_from_world: [
                0xba4f185b, 0xbd41a613, 0xbe328aff, 0x42190f79, 0x3e38f74d, 0xbb45cf3c, 0xaeb90485,
                0xc2a84bd4, 0xbc7f1785, 0xbf6e8773, 0x3e816422, 0x443b276a, 0, 0, 0, 0x3f800000,
            ]
            .map(f32::from_bits),
            shadow_axis: [0.0; 3],
            opacity: 1.0,
            upper_distance: 0.0,
            lower_distance: 0.0,
            light_strength: 1.0,
        };
        let mut actor = caster(1, 1.0, 4, Vec::new());
        actor.nodes = Some(vec![ShadowNode {
            component_index: 0,
            node_index: 0,
            unscaled_world_from_local: [
                0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0,
                0x3f800000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
            ]
            .map(f32::from_bits),
            scale: [0x3dfff463, 0x3dfff5dd, 0x3dfffec5].map(f32::from_bits),
            batches: Arc::from([ShadowBatch {
                lod: 1,
                positions: [
                    [0x3f800000, 0x40000000, 0x40400000],
                    [0x40200000, 0xc1080000, 0x41000000],
                    [0x43fa2492, 0x443bf497, 0x423d0506],
                ]
                .map(|point| point.map(f32::from_bits))
                .to_vec(),
                indices: Vec::new(),
            }]),
        }]);
        validate_caster(&actor).expect("valid scaled caster");
        let mut surface = [0; 34];
        surface[13] = 1;
        surface[27..33].copy_from_slice(&[4, 0, 128, 64, 64, 2]);
        let mut spans = [EMPTY_SHADOW_SPAN; 64];
        let mut pixels = [0; 64 * 64 * 2];
        let mut points = Vec::new();
        let mut stack = X87Stack::EMPTY;
        stack.st = [fparkan_x87::fld32(1.0); 8];
        let initial = stack;
        rasterize_page(
            &mut surface,
            &mut spans,
            &mut pixels,
            &mut stack,
            &mut points,
            &actor,
            0,
            projection,
            None,
            &mut 0x1f80,
        );
        assert_eq!(stack, initial);
        assert!(points.is_empty());

        rasterize_page(
            &mut surface,
            &mut spans,
            &mut pixels,
            &mut stack,
            &mut points,
            &actor,
            1,
            projection,
            None,
            &mut 0x1f80,
        );
        let expected = [
            [0x41d75464, 0x41f86b0c],
            [0x41825c36, 0x41c55800],
            [0x43915afa, 0xc3b0a0cd],
        ];
        assert_eq!(points.len(), expected.len());
        for (point, bits) in points.iter().zip(expected) {
            assert_eq!(point.map(f32::to_bits), bits);
        }
        let mut expected_stack = initial;
        expected_stack.status = 0x0120;
        expected_stack.st[6] = [0, 0, 0, 0, 0, 0x17, 0x28, 0x9a, 0x01, 0x40];
        expected_stack.st[7] = [0, 0, 0, 0, 0, 0xcd, 0xa0, 0xb0, 0x07, 0xc0];
        assert_eq!(stack, expected_stack);
    }

    #[test]
    fn rasterization_retains_and_merges_single_pixel_spans_across_frames() {
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let mut building = caster(1, 1.0, 3, Vec::new());
        let contribution = select_light(&building, &[light]).unwrap();
        let projection = make_projection(&building, contribution, 1.0).unwrap();
        let page_triangle = |points: [[f32; 2]; 3]| {
            triangle(
                points.map(|[x, y]| {
                    transform_point(
                        projection.world_from_shadow,
                        [x / 64.0 - 0.5, y / 64.0 - 0.5, 0.0],
                    )
                }),
                0,
            )
        };
        let build = |cache: &mut ShadowPageCache, index, caster: &ShadowCaster| {
            cache
                .build(
                    index,
                    ShadowScene {
                        lights: &[light],
                        casters: std::slice::from_ref(caster),
                        receivers: &[],
                        fade: 1.0,
                        smooth_passes: 0,
                        camera: None,
                        lod: ShadowLodSettings::default(),
                    },
                )
                .unwrap()
        };

        let mut cache = ShadowPageCache::default();
        building.triangles = vec![page_triangle([[2.0, 1.0], [2.0, 4.0], [2.0, 2.0]])];
        let first = build(&mut cache, 0, &building);
        assert_eq!(&cache.spans[1][..3], &[2, 2, 0xf000]);
        assert!(first.atlas_rgba8.iter().all(|&value| value == 0));

        building.triangles[0] = page_triangle([[2.0, 1.0], [6.0, 1.0], [2.0, 4.0]]);
        let merged = build(&mut cache, 1, &building);
        assert_eq!(&cache.spans[1][..3], &[2, 5, 0xf000]);
        assert!(merged.atlas_rgba8.iter().all(|&value| value == 0));

        building.triangles[0] = page_triangle([[2.0, 4.0], [6.0, 4.0], [2.0, 7.0]]);
        let flushed = build(&mut cache, 2, &building);
        let start = (SHADOW_ATLAS_WIDTH + 2) * 4;
        assert_eq!(&flushed.atlas_rgba8[start..start + 4], &[0, 0, 0, 255]);
        assert_eq!(&cache.spans[1][..2], &EMPTY_SHADOW_SPAN[..2]);
        cache.clear();
        assert_eq!(cache.spans, [EMPTY_SHADOW_SPAN; SHADOW_ATLAS_HEIGHT]);
    }

    #[test]
    fn small_shadow_page_matches_ngi_reverse_tail_at_nonzero_origin() {
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        // Slot 12 is the first 32x32 page, at (128, 128).
        let mut casters: Vec<_> = (1..=13).map(|id| caster(id, 1.0, 3, Vec::new())).collect();
        let last = &mut casters[12];
        let projection = make_projection(last, select_light(last, &[light]).unwrap(), 1.0).unwrap();
        let points = [[0.0, 0.0], [5.0, 0.0], [0.0, 4.0]].map(|[x, y]| {
            transform_point(
                projection.world_from_shadow,
                [x / 32.0 - 0.5, y / 32.0 - 0.5, 0.0],
            )
        });
        last.triangles.push(triangle(points, 0));
        let frame = build_shadow_frame(ShadowScene {
            lights: &[light],
            casters: &casters,
            receivers: &[],
            fade: 1.0,
            smooth_passes: 2,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .unwrap();
        // GOG Ngi32.dll 0x103f0, 0x10740, 0x25d70 with pitch 512.
        let mut expected = vec![0; SHADOW_ATLAS_WIDTH * SHADOW_ATLAS_HEIGHT * 4];
        for (y, row) in [
            [15, 15, 15, 11, 3],
            [15, 15, 14, 10, 4],
            [15, 11, 11, 4, 0],
            [7, 3, 5, 0, 0],
        ]
        .into_iter()
        .enumerate()
        {
            for (x, alpha) in row.into_iter().enumerate() {
                expected[((128 + y) * SHADOW_ATLAS_WIDTH + 128 + x) * 4 + 3] = alpha * 17;
            }
        }
        // In the cached path make slot 12 the first page selected, before
        // Lock supplies the pitch. Its byte offset must change from 256 to 65792.
        let mut cache = ShadowPageCache::default();
        let first = cache
            .build(
                0,
                ShadowScene {
                    lights: &[light],
                    casters: &casters[12..],
                    receivers: &[],
                    fade: 1.0,
                    smooth_passes: 2,
                    camera: Some(ShadowCamera {
                        position: [0.0, 0.0, 3.0],
                        viewport_width: 100.0,
                        horizontal_fov: std::f32::consts::FRAC_PI_2,
                    }),
                    lod: ShadowLodSettings::default(),
                },
            )
            .unwrap();
        assert_eq!(cache.page_slot(casters[12].id), Some(12));
        for atlas in [&frame.atlas_rgba8, &first.atlas_rgba8] {
            assert_eq!(atlas.len(), expected.len());
            for (index, (actual, expected)) in atlas.iter().zip(&expected).enumerate() {
                assert_eq!(actual, expected, "atlas byte {index}");
            }
        }
    }

    #[test]
    fn native_rounding_and_blur_preserve_asymmetric_page_edges() {
        use fparkan_x87::{fistp64, fld32};

        assert_eq!(fistp64(fld32(1.5)), 2);
        assert_eq!(fistp64(fld32(2.5)), 2);
        assert_eq!(fistp64(fld32(-0.5)), 0);
        assert_eq!(fistp64(fld32(-1.5)), -2);

        // GOG Ngi32.dll 0x25d70, ARGB4444 ramp. A nonzero argument
        // runs the reverse pass on the output of the forward pass.
        let mut surface = [0; 34];
        surface[13] = 1;
        surface[27] = 4;
        surface[29..32].copy_from_slice(&[8, 4, 4]);
        let mut stack = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        for (reverse, expected) in [
            (0, [2, 3, 4, 3, 6, 7, 8, 7, 10, 11, 12, 11, 12, 13, 14, 15]),
            (1, [2, 3, 4, 3, 6, 4, 5, 5, 10, 8, 9, 9, 12, 11, 12, 13]),
        ] {
            let mut pixels: Vec<_> = (0..16_u16).flat_map(|i| (i << 12).to_le_bytes()).collect();
            rows::blur_surface(&mut surface, &mut [], &mut pixels, reverse, &mut stack);
            for (texel, alpha) in pixels.chunks_exact(2).zip(expected) {
                assert_eq!(texel, [0, alpha << 4]);
            }
        }
    }

    #[test]
    fn robot_refresh_gate_matches_live_native_frame_parities() {
        let mut cache = ShadowPageCache::default();
        let robot = caster(7, 2.0, 4, Vec::new());
        let mut settings = [0; 36];
        settings[6] = 20;
        settings[12] = cache.robot_quality.refresh_mask;
        cache.begin_standalone_frame(0);
        let mut stack = X87Stack::EMPTY;
        let mut visible = 0;
        let (slot, _, skip) = assign_30640(
            &mut cache.standalone_heap,
            &mut cache.rng,
            STANDALONE_SHADE,
            &mut stack,
            &robot,
            None,
            ShadowLodSettings::default(),
            &settings,
            None,
            false,
            &mut visible,
        )
        .unwrap()
        .unwrap();
        assert!(!skip, "new page must be drawn");
        let projection = make_projection(
            &robot,
            LightContribution {
                direction: [0.0, 0.0, 1.0],
                strength: 1.0,
            },
            1.0,
        )
        .unwrap();
        // GOG CShade +0x30869, one retained page with phase 17356.
        cache.standalone_heap.set_word(
            STANDALONE_SHADE + 0xd3c + slot as u32 * 0x4c + 0x48,
            17356,
            0x30c93,
        );
        cache.slots[slot] = Some(ShadowCacheSlot {
            caster: robot.id,
            projection: Some(projection),
        });
        for (frame, reused) in [
            (16735810, false),
            (16735811, true),
            (16735812, false),
            (16735813, true),
        ] {
            cache.begin_standalone_frame(frame);
            let (next_slot, _, skip) = assign_30640(
                &mut cache.standalone_heap,
                &mut cache.rng,
                STANDALONE_SHADE,
                &mut stack,
                &robot,
                None,
                ShadowLodSettings::default(),
                &settings,
                None,
                false,
                &mut visible,
            )
            .unwrap()
            .unwrap();
            assert_eq!(next_slot, slot);
            assert_eq!(
                skip && cache.slots[slot].unwrap().projection.is_some(),
                reused
            );
        }
    }

    #[test]
    fn medium_robot_shadows_keep_three_frames_between_refreshes() {
        let quality = RobotShadowQuality::from_render_quality(Some(1));
        assert_eq!(quality.detail, 0.5);
        assert_eq!(quality.smooth_passes, 0);
        assert!(!RobotShadowQuality::from_render_quality(Some(0)).enabled);
        let mut cache = ShadowPageCache::with_robot_quality(quality);
        let robot = caster(7, 2.0, 4, Vec::new());
        let mut settings = [0; 36];
        settings[6] = 20;
        settings[12] = quality.refresh_mask;
        let mut stack = X87Stack::EMPTY;
        let mut visible = 0;
        cache.begin_standalone_frame(0);
        let (slot, _, _) = assign_30640(
            &mut cache.standalone_heap,
            &mut cache.rng,
            STANDALONE_SHADE,
            &mut stack,
            &robot,
            None,
            ShadowLodSettings::default(),
            &settings,
            None,
            false,
            &mut visible,
        )
        .unwrap()
        .unwrap();
        let projection = make_projection(
            &robot,
            LightContribution {
                direction: [0.0, 0.0, 1.0],
                strength: 1.0,
            },
            1.0,
        )
        .unwrap();
        cache.standalone_heap.set_word(
            STANDALONE_SHADE + 0xd3c + slot as u32 * 0x4c + 0x48,
            17356,
            0x30c93,
        );
        cache.slots[slot] = Some(ShadowCacheSlot {
            caster: robot.id,
            projection: Some(projection),
        });
        for frame in 0..8 {
            cache.begin_standalone_frame(frame);
            let (next_slot, _, skip) = assign_30640(
                &mut cache.standalone_heap,
                &mut cache.rng,
                STANDALONE_SHADE,
                &mut stack,
                &robot,
                None,
                ShadowLodSettings::default(),
                &settings,
                None,
                false,
                &mut visible,
            )
            .unwrap()
            .unwrap();
            assert_eq!(next_slot, slot);
            assert_eq!(
                skip && cache.slots[slot].unwrap().projection.is_some(),
                frame % 4 != 0
            );
        }
    }

    #[test]
    fn page_selection_keeps_both_lod_groups_for_object_zero() {
        let mut cache = ShadowPageCache::default();
        cache.seed_terrain_27d40(None, 0x119e_61b7);
        cache.begin_standalone_frame(0);
        let mut settings = [0; 36];
        settings[6] = 20;
        settings[12] = 1;
        let robot = caster(0, 1.0, 4, Vec::new());
        let near = ShadowCamera {
            position: [0.0; 3],
            viewport_width: 100.0,
            horizontal_fov: std::f32::consts::FRAC_PI_2,
        };
        let far = ShadowCamera {
            position: [0.0, 0.0, 4.0],
            ..near
        };
        let mut stack = X87Stack::EMPTY;
        let mut visible = 0;
        // GOG 30640, s7m6-flow.log: one object, LOD 1/2/1, seed 119e61b7.
        for (camera, slot, lod, phase, random, skip) in [
            (near, 0, 1, 0x265, 0x0265_159e, false),
            (far, 12, 2, 0x138f, 0x138f_55e9, false),
            (near, 0, 1, 0x265, 0x138f_55e9, true),
        ] {
            let result = assign_30640(
                &mut cache.standalone_heap,
                &mut cache.rng,
                STANDALONE_SHADE,
                &mut stack,
                &robot,
                Some(camera),
                ShadowLodSettings::default(),
                &settings,
                None,
                false,
                &mut visible,
            )
            .unwrap();
            assert_eq!(result, Some((slot, lod, skip)));
            let page = STANDALONE_SHADE + 0xd3c + slot as u32 * 0x4c;
            assert_eq!(cache.standalone_heap.word(page, 0x30c08), 1);
            assert_eq!(cache.standalone_heap.word(page + 0x48, 0x30c6a), phase);
            assert_eq!(cache.rng.state(), random);
        }
        assert_eq!(
            cache
                .standalone_heap
                .word(STANDALONE_SHADE + 0xd3c, 0x30c08),
            1
        );
        assert_eq!(
            cache
                .standalone_heap
                .word(STANDALONE_SHADE + 0xd3c + 12 * 0x4c, 0x30c08),
            1
        );
        assert_eq!(
            cache
                .standalone_heap
                .word(STANDALONE_SHADE + 0xce0, 0x30894),
            2
        );
    }

    #[test]
    fn page_selection_respects_native_group_flags_and_exact_limit() {
        let mut cache = ShadowPageCache::default();
        cache.begin_standalone_frame(0);
        let mut settings = [0; 36];
        settings[6] = 20;
        let robot = caster(0, 1.0, 4, Vec::new());
        let heap = &mut cache.standalone_heap;
        let rng = &mut cache.rng;
        let shade = STANDALONE_SHADE;
        heap.set_word(shade + 0x15f8, 0, 0x2a789);
        heap.set_word(shade + 0x15fc, 0, 0x2a795);
        heap.set_word(shade + 0xd34, 0xaabb_ccdd, 0x306bf);
        let mut stack = X87Stack::EMPTY;
        let mut visible = 0;
        let mut select = |heap: &mut Heap| {
            assign_30640(
                heap,
                rng,
                shade,
                &mut stack,
                &robot,
                None,
                ShadowLodSettings::default(),
                &settings,
                None,
                false,
                &mut visible,
            )
            .unwrap()
        };
        let before = heap.clone();
        assert_eq!(select(heap), None);
        assert_eq!(*heap, before);
        heap.set_word(shade + 0x15fc, 1, 0x2a795);
        let mut expected = heap.clone();
        expected.set_word(shade + 0xd2c, 4, 0x306a4);
        expected.set_byte(shade + 0xd34, 0, 0x306bf);
        assert_eq!(select(heap), None);
        assert_eq!(*heap, expected);
        heap.set_word(shade + 0x15f8, 1, 0x2a789);
        heap.set_word(shade + 0xd38, 20, 0x306d1);
        heap.set_word(shade + 0xd34, 0xaabb_ccdd, 0x306bf);
        expected = heap.clone();
        expected.set_byte(shade + 0xd34, 0, 0x306e2);
        assert_eq!(select(heap), None);
        assert_eq!(*heap, expected);
        heap.set_word(shade + 0xd38, 21, 0x306d1);
        assert_eq!(select(heap), Some((0, 0, false)));
        assert_eq!(heap.word(shade + 0xd38, 0x30880), 22);
    }

    #[test]
    fn terrain_seed_and_page_selection_use_the_environment_rng() {
        let mut cache = ShadowPageCache::default();
        let mut environment = EnvironmentSystem::new(1);
        cache.seed_terrain_27d40(Some(&mut environment), 0x119e_61b7);
        assert_eq!(environment.rng.state(), 0x119e_61b7);
        assert_eq!(cache.rng.state(), 1);
        cache.begin_standalone_frame(0);
        let mut settings = [0; 36];
        settings[6] = 20;
        let robot = caster(0, 1.0, 4, Vec::new());
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        for _ in 0..2 {
            build_shadow_frame_inner(
                ShadowScene {
                    lights: &[],
                    casters: std::slice::from_ref(&robot),
                    receivers: &[],
                    fade: 1.0,
                    smooth_passes: 0,
                    camera: None,
                    lod: ShadowLodSettings::default(),
                },
                Some(&mut cache),
                0,
                None,
                None,
                &settings,
                Some(&mut environment),
                &mut stack,
                &mut mxcsr,
            )
            .unwrap();
            assert_eq!(environment.rng.state(), 0x0265_159e);
            assert_eq!(cache.rng.state(), 1);
            assert_eq!(
                cache
                    .standalone_heap
                    .word(STANDALONE_SHADE + 0xd3c + 0x48, 0x30c6a),
                0x265
            );
        }
        assert_eq!(cache.page_slot(0), Some(0));
    }

    #[test]
    fn terrain_shadow_frustum_uses_the_open_shade_before_the_caster_budget() {
        const SHADE: u32 = 0x3000_0000;
        const FIRST: u32 = SHADE + 0x600;
        const SECOND: u32 = SHADE + 0x800;
        let mut heap = Heap::default();
        let mut words = vec![0xbaad_f00d; 0x1950 / 4];
        words[1] = 0x100650e8;
        words[0x76c / 4] = FIRST;
        words[0xd34 / 4] = 0xaabb_ccdd;
        words[0x15f8 / 4] = 1;
        words[0x15fc / 4] = 1;
        words[0xd38 / 4] = 0;
        words[0x1650 / 4..0x1660 / 4].copy_from_slice(&[1, 0x3f800000, 1, 0x3f800000]);
        // Keep pages occupied and too young, so the test observes sphere
        // visibility independently of a successful page assignment.
        for i in 0..SHADOW_PAGE_COUNT {
            let p = (0xd3c + 0x4c * i) / 4;
            words[p] = 0x6001_1988 + 16 * i as u32;
            words[p + 1] = 0;
        }
        for (address, normal) in [(FIRST, 1.0f32), (SECOND, -1.0f32)] {
            let plane = ((address - SHADE) / 4) as usize;
            words[plane..plane + 4].copy_from_slice(&[normal.to_bits(), 0, 0, 0]);
            for others in words[plane + 4..plane + 24].chunks_exact_mut(4) {
                others.copy_from_slice(&[0, 0, 0, 1.0f32.to_bits()]);
            }
        }
        heap.blocks.insert(SHADE, words);
        let mut casters: Vec<_> = (0..23)
            .map(|id| {
                let mut caster = caster(id, 0.0, 4, Vec::new());
                caster.sphere.center = [-100.0, 0.0, 0.0];
                caster
            })
            .collect();
        for (id, x, radius) in [
            (23, -99.0, 0.0),
            (24, -103.0, 4.0),
            (25, 103.0, 1.0),
            (26, -104.0, 4.0),
        ] {
            let mut caster = caster(id, radius, 4, Vec::new());
            caster.sphere.center = [x, 0.0, 0.0];
            casters.push(caster);
        }
        let original = casters.clone();
        let mut stack = X87Stack {
            status: 0x20,
            ..X87Stack::EMPTY
        };
        stack.fld_m32(1.0f32.to_bits());
        let live_st0 = stack.st[0];
        let mut rng = NativeRng::new(1);
        let mut settings = [0; 36];
        settings[6] = 100;
        let mut owner: Camera = [0; 0x1a4 / 4];
        owner[0] = 0x100665b4;
        owner[1] = 0x10066558;
        owner[0x10 / 4] = u32::MAX;
        owner[0x19c / 4] = 0x5ffe_f000;
        let original_owner = owner;
        let mut component: BufferingCamera = [0; 0x2ac / 4];
        component[0] = 0x10066344;
        component[0x288 / 4] = 1;
        component[0x10 / 4..0x20 / 4].copy_from_slice(&[0, 0, 1280, 600]);
        component[0x234 / 4] = 0x3f851eb8;

        let mut expected_heap = heap.clone();
        let words = expected_heap.blocks.get_mut(&SHADE).unwrap();
        words[0x15e8 / 4..0x15f8 / 4].copy_from_slice(&[
            (-104.0f32).to_bits(),
            0,
            0,
            4.0f32.to_bits(),
        ]);
        words[0xd34 / 4] = 0xaabb_cc00;
        words[0xd2c / 4] = 4;
        words[0xcdc / 4] = 53;
        // Native GOG 30640 through 2b6b0, s7m7-flow.cpp, with every page occupied.
        for (pointer, expected_ids, expected_sw) in [
            (FIRST, vec![23, 24, 25], 0x7820),
            (SECOND, (0..25).chain([26]).collect(), 0x3920),
        ] {
            heap.set_word(SHADE + 0x76c, pointer, 0x320f5);
            expected_heap.set_word(SHADE + 0x76c, pointer, 0x320f5);
            let mut visible = 0;
            let mut ids = Vec::new();
            for caster in &casters {
                let before = visible;
                assert_eq!(
                    assign_30640(
                        &mut heap,
                        &mut rng,
                        SHADE,
                        &mut stack,
                        caster,
                        None,
                        ShadowLodSettings::default(),
                        &settings,
                        Some((&mut owner, &component)),
                        false,
                        &mut visible
                    )
                    .unwrap(),
                    None
                );
                if visible != before {
                    ids.push(caster.id);
                }
            }
            assert_eq!(ids, expected_ids);
            assert_eq!(casters, original);
            assert_eq!(owner, original_owner);
            assert_eq!(heap, expected_heap);
            assert_eq!(
                (stack.status, stack.tags, stack.st[0]),
                (expected_sw, 0x3fff, live_st0)
            );
            assert_eq!(rng.state(), 1);
        }
    }

    #[test]
    fn robot_page_holds_shape_and_basis_between_refreshes_but_tracks_translation() {
        let mut robot = caster(
            7,
            2.0,
            4,
            vec![triangle(
                [[-0.8, -0.8, 0.0], [0.0, 0.8, 0.0], [0.8, -0.8, 0.0]],
                0,
            )],
        );
        let mut receivers = vec![triangle(
            [[-20.0, -20.0, 1.0], [0.0, 20.0, 1.0], [20.0, -20.0, 1.0]],
            0,
        )];
        let mut light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let render = |cache: &mut ShadowPageCache,
                      frame_index: u64,
                      robot: &ShadowCaster,
                      light,
                      receivers: &[ShadowTriangle]| {
            cache
                .build(
                    frame_index,
                    ShadowScene {
                        lights: &[light],
                        casters: std::slice::from_ref(robot),
                        receivers,
                        fade: 1.0,
                        smooth_passes: 1,
                        camera: None,
                        lod: ShadowLodSettings::default(),
                    },
                )
                .unwrap()
        };
        let mut cache = ShadowPageCache::default();
        let first = render(&mut cache, 1, &robot, light, &receivers);
        assert!(first.atlas_rgba8.iter().any(|&value| value != 0));
        assert!(!first.vertices.is_empty());
        robot.sphere.center[0] = 2.0;
        for vertex in &mut robot.triangles[0].positions {
            vertex[0] = vertex[0] * 0.25 + 2.0;
            vertex[1] *= 0.25;
        }
        for vertex in &mut receivers[0].positions {
            vertex[0] += 2.0;
        }
        if let ShadowLight::Directional { direction, .. } = &mut light {
            *direction = [0.4, 0.0, 1.0];
        }
        let held = render(&mut cache, 2, &robot, light, &receivers);
        assert!(
            held.atlas_rgba8 == first.atlas_rgba8,
            "intermediate frame must reuse the raster"
        );
        assert_eq!(held.vertices.len(), first.vertices.len());
        for (a, b) in first.vertices.iter().zip(&held.vertices) {
            assert!((b.position[0] - a.position[0] - 2.0).abs() < 1.0e-5);
            assert!((b.position[1] - a.position[1]).abs() < 1.0e-5);
            assert!((b.position[2] - a.position[2]).abs() < 1.0e-5);
            assert_eq!(b.uv, a.uv);
        }
        let retried = render(&mut cache, 2, &robot, light, &receivers);
        assert!(
            retried.atlas_rgba8 == held.atlas_rgba8,
            "a retry must hold the same raster"
        );
        assert_eq!(retried.vertices, held.vertices);
        let refreshed = render(&mut cache, 3, &robot, light, &receivers);
        assert!(
            refreshed.atlas_rgba8 != first.atlas_rgba8,
            "next refresh must use the changed pose"
        );
    }

    #[test]
    fn native_lod_uses_projected_measure_and_reuses_page_slots() {
        let mut building = caster(41, 1.0, 3, Vec::new());
        building.sphere.center = [0.0, 0.0, 1.05];
        let camera = ShadowCamera {
            position: [0.0, 0.0, 0.0],
            viewport_width: 100.0,
            horizontal_fov: std::f32::consts::FRAC_PI_2,
        };
        let mut stack = X87Stack::EMPTY;
        let close_lod = projected_shadow_lod(
            &mut stack,
            STANDALONE_SHADE + 4,
            &building,
            camera,
            ShadowLodSettings::default(),
        )
        .unwrap();
        assert_eq!(close_lod, 1);

        let mut cache = ShadowPageCache::default();
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let first = cache
            .build(
                1,
                ShadowScene {
                    lights: &[light],
                    casters: &[building.clone()],
                    receivers: &[],
                    fade: 1.0,
                    smooth_passes: 0,
                    camera: Some(camera),
                    lod: ShadowLodSettings::default(),
                },
            )
            .expect("first cached frame");
        assert_eq!(
            first.atlas_rgba8.len(),
            SHADOW_ATLAS_WIDTH * SHADOW_ATLAS_HEIGHT * 4
        );
        let slot = cache.page_slot(building.id).expect("cached page");
        let second = cache
            .build(
                2,
                ShadowScene {
                    lights: &[light],
                    casters: &[building],
                    receivers: &[],
                    fade: 1.0,
                    smooth_passes: 0,
                    camera: Some(camera),
                    lod: ShadowLodSettings::default(),
                },
            )
            .expect("reused cached frame");
        assert_eq!(cache.page_slot(41), Some(slot));
        assert_eq!(second.atlas_rgba8.len(), first.atlas_rgba8.len());
    }

    #[test]
    fn native_lod_rejects_small_and_returns_interface_for_unknown_shadow_objects() {
        let camera = ShadowCamera {
            position: [0.0, 0.0, 0.0],
            viewport_width: 100.0,
            horizontal_fov: std::f32::consts::FRAC_PI_2,
        };
        let mut robot = caster(1, 1.0, 4, Vec::new());
        robot.sphere.center = [0.0, 0.0, 100.0];
        let mut stack = X87Stack::EMPTY;
        assert_eq!(
            projected_shadow_lod(
                &mut stack,
                STANDALONE_SHADE + 4,
                &robot,
                camera,
                ShadowLodSettings::default()
            )
            .unwrap(),
            8
        );
        let unknown = caster(2, 100.0, 10, Vec::new());
        // GOG Terrain.dll 0x2b6b0, s7m7-lod-small.hex (kind 9) and
        // s7m7-lod.hex (kind 10): unknown kinds return the current SI.
        assert_eq!(
            projected_shadow_lod(
                &mut stack,
                STANDALONE_SHADE + 4,
                &unknown,
                camera,
                ShadowLodSettings::default()
            )
            .unwrap(),
            STANDALONE_SHADE + 4
        );
    }

    #[test]
    fn live_page_selection_queries_lod_with_open_camera_and_shade_settings() {
        const SI: u32 = STANDALONE_SHADE + 4;
        const SPHERE: u32 = SI + 0x15e4;
        // GOG Terrain.dll 0x2b6b0, s7m7-lod.cpp. The last case retains raw SI
        // for kind 10, which must reach page selection without narrowing.
        let cases = [
            (
                4,
                1280,
                [200.0, 50.0, 15.0, 1.1],
                [1, 0x3f80_0000, 1, 0x3f80_0000],
                (3, 3, SI, 0x40d1_983f),
                12,
            ),
            (
                4,
                50,
                [0.0, 0.0, 0.0, 1.1],
                [0, 0x4000_0000, 1, 0x3f80_0000],
                (0, 0, SI, 0x4248_0000),
                0,
            ),
            (
                10,
                800,
                [0.0, 0.0, 0.0, 1.1],
                [1, 0x3f80_0000, 1, 0x3f80_0000],
                (SI, SPHERE, 0x4448_0000, 0x4448_0000),
                12,
            ),
        ];
        for (kind, width, sphere, lod_settings, expected_lod, slot) in cases {
            let [x, y, z, radius] = sphere;
            let mut object = caster(0, radius, kind, Vec::new());
            object.sphere.center = [x, y, z];
            let sphere = sphere.map(f32::to_bits);
            let mut cache = ShadowPageCache::default();
            cache.begin_standalone_frame(0);
            let heap = &mut cache.standalone_heap;
            heap.set_word(SI, 0x100650e8, 0x30768);
            heap.set_word(STANDALONE_SHADE + 0x76c, STANDALONE_SHADE + 0x600, 0x320f5);
            for (i, word) in lod_settings.into_iter().enumerate() {
                heap.set_word(SI + 0x164c + 4 * i as u32, word, 0x2b6b0);
            }
            let mut owner: Camera = [0; 0x1a4 / 4];
            owner[0] = 0x100665b4;
            owner[1] = 0x10066558;
            owner[0x10 / 4] = u32::MAX;
            owner[0x19c / 4] = 0x5ffe_f000;
            let mut component: BufferingCamera = [0; 0x2ac / 4];
            component[0] = 0x10066344;
            component[0x288 / 4] = 1;
            component[0x10 / 4..0x20 / 4].copy_from_slice(&[0, 0, width, 600]);
            component[0x234 / 4] = 0x3f85_1eb8;
            let mut stack = X87Stack {
                status: 0x0020,
                ..X87Stack::EMPTY
            };
            let mut expected_stack = stack;
            let mut expected_owner = owner;
            let mut isolated_heap = heap.clone();
            let (eax, _, _, _) = fparkan_x87::terrain::shadow::shadow_visibility_30640(
                &mut expected_stack,
                &mut isolated_heap,
                STANDALONE_SHADE,
                sphere,
            );
            assert_eq!(eax & 255, 1);
            assert_eq!(
                (expected_stack.status, expected_stack.tags),
                (0x0020, 0xffff)
            );
            assert_eq!(
                lod_2b6b0(
                    &mut expected_stack,
                    SI,
                    &mut expected_owner,
                    &component,
                    SPHERE,
                    sphere,
                    kind,
                    lod_settings
                )
                .unwrap(),
                expected_lod
            );
            if width == 1280 {
                assert_eq!(
                    (expected_stack.status, expected_stack.tags),
                    (0x0120, 0xffff)
                );
            }
            // Contradict the actual camera and the stored detail settings to
            // ensure the live pair and CShade words drive the LOD.
            let preview = ShadowCamera {
                position: object.sphere.center,
                viewport_width: 100.0,
                horizontal_fov: 0.7,
            };
            let preview_lod = ShadowLodSettings {
                robot_min_lod: 7,
                building_min_lod: 7,
                robot_detail: 0.125,
                building_detail: 0.125,
            };
            let mut settings = [0; 36];
            settings[6] = 20;
            let mut visible = 0;
            let result = assign_30640(
                heap,
                &mut cache.rng,
                STANDALONE_SHADE,
                &mut stack,
                &object,
                Some(preview),
                preview_lod,
                &settings,
                Some((&mut owner, &component)),
                false,
                &mut visible,
            )
            .unwrap();
            assert_eq!(result, Some((slot, expected_lod.0, false)));
            assert_eq!(visible, 1);
            assert_eq!(stack, expected_stack);
            assert_eq!(owner, expected_owner);
            let saved_sphere = std::array::from_fn(|i| heap.word(SPHERE + 4 * i as u32, 0x30768));
            assert_eq!(saved_sphere, sphere);
            assert_eq!(heap.word(STANDALONE_SHADE + 0xd38, 0x30880), 1);
            assert_eq!(
                heap.word(STANDALONE_SHADE + 0xd3c + slot as u32 * 0x4c, 0x30c08),
                1
            );
        }
    }

    #[test]
    fn standalone_lod_requires_representable_pixel_width() {
        let robot = caster(0, 1.0, 4, Vec::new());
        let mut stack = X87Stack::EMPTY;
        for width in [50.5, 2147483648.0, f32::INFINITY, f32::NAN] {
            let camera = ShadowCamera {
                position: [0.0; 3],
                viewport_width: width,
                horizontal_fov: 1.04,
            };
            let result = projected_shadow_lod(
                &mut stack,
                STANDALONE_SHADE + 4,
                &robot,
                camera,
                ShadowLodSettings::default(),
            );
            assert!(
                matches!(result, Err(ShadowError::InvalidInput(message)) if message.contains("0x2b6b0"))
            );
        }
    }

    #[test]
    fn page_cache_keeps_current_frame_slots_unique_and_rejects_stale_overflow() {
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let casters = (0..40)
            .map(|id| caster(id, 1.0, 3, Vec::new()))
            .collect::<Vec<_>>();
        let mut cache = ShadowPageCache::default();

        for (frame, (start, expected_used)) in [(0, 20), (20, 16), (20, 16)].into_iter().enumerate()
        {
            let selected = casters[start..start + 20].to_vec();
            let _frame = cache
                .build(
                    frame as u64,
                    ShadowScene {
                        lights: &[light],
                        casters: &selected,
                        receivers: &[],
                        fade: 1.0,
                        smooth_passes: 0,
                        camera: None,
                        lod: ShadowLodSettings::default(),
                    },
                )
                .expect("cached multi-frame shadow build");

            let used = (0..SHADOW_PAGE_COUNT)
                .filter(|&index| {
                    let page = STANDALONE_SHADE + 0xd3c + index as u32 * 0x4c;
                    cache.standalone_heap.word(page, 0x30c08) != 0
                        && cache.standalone_heap.word(page + 4, 0x30c31) == 0
                })
                .collect::<Vec<_>>();
            assert_eq!(used.len(), expected_used);
            let mut owners = used
                .iter()
                .map(|&index| cache.slots[index].expect("used slot owner").caster)
                .collect::<Vec<_>>();
            owners.sort_unstable();
            owners.dedup();
            assert_eq!(owners.len(), used.len(), "two current casters share a page");

            for id in 0..40 {
                let owner_count = cache
                    .slots
                    .iter()
                    .flatten()
                    .filter(|slot| slot.caster == id)
                    .count();
                assert!(owner_count <= 1, "caster {id} owns duplicate page slots");
            }
        }

        // The second frame has more new casters than the aged fallback range
        // can accept.  Rejected records must remain unowned rather than being
        // assigned an occupied stateless index.
        assert!(cache.page_slot(36).is_none());
        assert!(cache.page_slot(37).is_none());
        assert!(cache.page_slot(38).is_none());
        assert!(cache.page_slot(39).is_none());
    }

    #[test]
    fn receiver_masks_are_full_exclusions() {
        let caster = caster(1, 1.0, 4, Vec::new());
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let ground = triangle([[-1.0, -1.0, 1.0], [0.0, 1.0, 1.0], [1.0, -1.0, 1.0]], 0);
        let excluded = triangle(
            [[-1.0, -1.0, 1.0], [0.0, 1.0, 1.0], [1.0, -1.0, 1.0]],
            SHADOW_FOUR_RAY_MASK,
        );
        let accepted = build_shadow_frame(ShadowScene {
            lights: &[light],
            casters: &[caster.clone()],
            receivers: &[ground],
            fade: 1.0,
            smooth_passes: 0,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .expect("unmasked ground receiver");
        let filtered = build_shadow_frame(ShadowScene {
            lights: &[light],
            casters: &[caster],
            receivers: &[ground, excluded],
            fade: 1.0,
            smooth_passes: 0,
            camera: None,
            lod: ShadowLodSettings::default(),
        })
        .expect("masked receiver");
        assert_eq!(filtered.vertices.len(), accepted.vertices.len());
        assert_eq!(filtered.indices.len(), accepted.indices.len());
    }

    #[test]
    fn degenerate_receivers_with_supplied_normal_are_skipped_without_losing_neighbors() {
        let caster = caster(1, 1.0, 3, Vec::new());
        let light = ShadowLight::Directional {
            direction: [0.0, 0.0, 1.0],
            rgb: [1.0; 3],
            active: true,
            flags: SHADOW_PRIMARY_DIRECTIONAL_FLAG,
        };
        let valid = triangle([[-1.0, -1.0, 1.0], [0.0, 1.0, 1.0], [1.0, -1.0, 1.0]], 0);
        let point = ShadowTriangle {
            positions: [[0.0, 0.0, 1.0]; 3],
            normal: [0.0, 0.0, 1.0],
            mask: 0,
        };
        let collinear = ShadowTriangle {
            positions: [[-1.0, 0.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]],
            normal: [0.0, 0.0, 1.0],
            mask: 0,
        };
        let build = |receivers: &[ShadowTriangle]| {
            build_shadow_frame(ShadowScene {
                lights: &[light],
                casters: &[caster.clone()],
                receivers,
                fade: 1.0,
                smooth_passes: 0,
                camera: None,
                lod: ShadowLodSettings::default(),
            })
            .expect("shadow frame")
        };

        let expected = build(&[valid]);
        let actual = build(&[point, collinear, valid]);
        assert!(!expected.indices.is_empty(), "valid neighbor must render");
        assert_eq!(actual.vertices, expected.vertices);
        assert_eq!(actual.indices, expected.indices);
    }

    fn triangle(positions: [[f32; 3]; 3], mask: u32) -> ShadowTriangle {
        ShadowTriangle {
            positions,
            normal: normalize(cross(
                sub(positions[1], positions[0]),
                sub(positions[2], positions[0]),
            ))
            .unwrap_or([0.0; 3]),
            mask,
        }
    }

    fn caster(
        id: u32,
        radius: f32,
        native_kind: u32,
        triangles: Vec<ShadowTriangle>,
    ) -> ShadowCaster {
        ShadowCaster {
            id,
            world_axes: identity_axes(),
            sphere: ShadowSphere {
                center: [0.0; 3],
                radius,
            },
            native_kind,
            triangles,
            nodes: None,
        }
    }
}
