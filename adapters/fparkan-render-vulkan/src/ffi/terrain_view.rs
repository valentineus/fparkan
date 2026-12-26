//! Terrain camera calls on the live Ngi32 renderer and their D3D7 outputs.

use ash::vk;
use fparkan_terrain::camera_layer::{render_1e870, render_1ea40, vtable_for_type};
use fparkan_x87::ngi32::create::{renderer_mut, renderer_ref, RENDERER_VTABLE};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::ngi32::render::get_info_7fb0;
use fparkan_x87::ngi32::sound::listener::LISTENER_VTABLE;
use fparkan_x87::ngi32::view::set_view_7170;
use fparkan_x87::terrain::{buffering_camera, camera};
use fparkan_x87::X87Stack;

use super::dx7::Dx7;
use super::ngi_com::Ngi;
use super::ngi_startup;
use super::terrain_buffers::shade::{get_shade_27720, query_28790};
use super::{CockpitTerrainProjection, VulkanSmokeRendererError, VulkanStaticCamera};

mod activation;
mod enter;
mod instrument;
mod lifetime;
mod open;
mod overlay;
mod pose;
mod reflection;

const MATRIX_ADDRESS: u32 = 0x5fff_0000;
const OWNER_ADDRESS: u32 = MATRIX_ADDRESS - 0x60;
const COMPONENT_ADDRESS: u32 = 0x5ffe_f000;

// Terrain.dll RVA 0x4fb60 @0x4fb7a..0x4fb82, listener slot +0x08.
fn notify_listener_4fb82(heap: &Heap, listener: u32, id: u32, arg: u32) -> u32 {
    let vtable = heap.word(listener, 0x4fb7a);
    assert_eq!(
        vtable, LISTENER_VTABLE,
        "Terrain.dll RVA 0x4fb82: invalid camera listener vtable"
    );
    let eax = fparkan_platform::ngi32::vrt_unbind(vtable, [arg]);
    eprintln!(
        "ngi32_coverage terrain_listener_notify listener={listener:08x} id={id:08x} arg={arg:08x} eax={eax:08x}"
    );
    eax
}

fn report_uninitialized<C>(_: &mut C, method: u32, args: [u32; 3]) {
    match args[1] {
        0x6dcdc => panic!("Terrain.dll RVA 0x4d650: null renderer in CBufferingCamera"),
        0x6dd1c => panic!("Terrain.dll RVA 0x4d6a0: null primitive buffer in CBufferingCamera"),
        _ => panic!("Terrain.dll RVA 0x4fe60 (method {method:#x}): Camera component was not properly initialized in CBufferingCamera, TERRAIN.DLL"),
    }
}

pub(super) struct TerrainView {
    pub(super) stack: X87Stack,
    // The Terrain.dll global matrix/mask and the independent 0x4e690 registration.
    pub(super) camera_globals_73460: [u32; 28],
    #[allow(dead_code)]
    pub(super) camera_atexit_4e690: u32,
    pub(super) main: CameraPair,
    cockpit_projection: Option<ActiveCockpitProjection>,
    pub(super) instruments: [CameraPair; 2],
    pub(in crate::ffi) reflection: CameraPair,
    pub(in crate::ffi) reflection_71f80: u32,
    pub(super) guard_73994: u32,
    pub(super) atexit: u32,
    pub(super) owner_7355c: u32,
    pub(super) layer_globals_71c88: [u32; 6],
    pub(in crate::ffi) debug_keys_ea: u8,
    pub(in crate::ffi) overlay_toggle_10a618: u8,
}

#[derive(Clone, Copy)]
struct ActiveCockpitProjection {
    source: CockpitTerrainProjection,
    saved_main_projection: [u32; 6],
}

#[derive(Clone, Copy)]
pub(super) struct CameraPair {
    pub(super) owner: camera::Camera,
    pub(super) component: buffering_camera::BufferingCamera,
    pub(super) wrapper: [u32; 3],
    pub(super) owner_address: u32,
    pub(super) component_address: u32,
    matrix_present: bool,
}

impl CameraPair {
    const fn storage(owner_address: u32, component_address: u32, instrument: bool) -> Self {
        Self {
            owner: [0; 0x1a4 / 4],
            component: [0; 0x2ac / 4],
            wrapper: [0; 3],
            owner_address,
            component_address,
            matrix_present: instrument,
        }
    }

    // Terrain.dll RVA 0x4e3f0, provider slot +0x20 (0x55110).
    // The caller uses the address written to out; the callback EAX is unused.
    fn query_matrix_provider(
        owner: &mut camera::Camera,
        owner_address: u32,
        matrix_present: bool,
        provider: u32,
        selector: u32,
        out: &mut u32,
    ) -> u32 {
        assert_eq!(
            provider,
            owner_address.wrapping_add(4),
            "Terrain.dll RVA 0x4e3f0: unknown matrix provider"
        );
        assert_eq!(
            owner[1], 0x10066558,
            "Terrain.dll RVA 0x4e3f0: invalid matrix provider vtable"
        );
        if matrix_present {
            let offset =
                camera::query_matrix(owner, selector).unwrap_or_else(|error| panic!("{error}"));
            *out = owner_address.wrapping_add(offset);
        } else {
            *out = 0;
        }
        0
    }

    fn query_owner(&self, this: u32, id: u32, out: &mut u32) -> u32 {
        assert_eq!(
            this, self.owner_address,
            "Terrain.dll RVA 0x4ef40: unknown owner"
        );
        camera::query_4ef40(&self.owner, this, id, out, |address, id, out| {
            assert_eq!(
                address,
                self.component_address.wrapping_add(8),
                "Terrain.dll RVA 0x4fca0: unknown query interface"
            );
            buffering_camera::query_inner_4d180(address, id, out)
        })
    }
}

impl TerrainView {
    pub(super) fn new() -> Self {
        let mut camera_globals_73460 = [0; 28];
        let mut camera_atexit_4e690 = 0;
        buffering_camera::init_4e560(&mut camera_globals_73460, |handler| {
            camera_atexit_4e690 = handler;
            0
        });
        buffering_camera::init_4e6c0(&mut camera_globals_73460);
        Self {
            stack: X87Stack::EMPTY,
            camera_globals_73460,
            camera_atexit_4e690,
            main: CameraPair::storage(0, 0, false),
            cockpit_projection: None,
            instruments: [CameraPair::storage(0, 0, true); 2],
            reflection: CameraPair::storage(0, 0, false),
            reflection_71f80: 0,
            guard_73994: 0,
            atexit: 0,
            owner_7355c: 0,
            layer_globals_71c88: [0; 6],
            debug_keys_ea: 0,
            overlay_toggle_10a618: 0,
        }
    }

    #[cfg(test)]
    pub(in crate::ffi) fn prepare_camera_pairs_for_test(&mut self) {
        for (index, pair) in std::iter::once(&mut self.main)
            .chain(&mut self.instruments)
            .enumerate()
        {
            let offset = (index as u32).wrapping_mul(0x2000);
            let owner_address = OWNER_ADDRESS.wrapping_sub(offset);
            *pair = CameraPair::new(
                owner_address,
                COMPONENT_ADDRESS.wrapping_sub(offset),
                pair.matrix_present,
                &self.camera_globals_73460,
                &mut self.stack,
                |size| {
                    assert_eq!(size, 40);
                    owner_address.wrapping_add(0x1b8)
                },
            );
        }
    }
}

/// The viewport and transforms installed by the first world's layer prologue.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct WorldView {
    pub(super) viewport: [u32; 6],
    pub(super) view: [u32; 16],
    pub(super) projection: [u32; 16],
}

impl WorldView {
    pub(super) fn from_dx7(dx7: &Dx7) -> Self {
        Self {
            viewport: dx7
                .viewport()
                .expect("Ngi32.dll RVA 0x7170: missing viewport"),
            view: dx7
                .transform(2)
                .expect("Ngi32.dll RVA 0x7170: missing view"),
            projection: dx7
                .transform(3)
                .expect("Ngi32.dll RVA 0x7170: missing projection"),
        }
    }

    pub(super) fn vulkan_camera(&self) -> Result<VulkanStaticCamera, VulkanSmokeRendererError> {
        let view = self.view.map(f32::from_bits);
        let mut projection = self.projection.map(f32::from_bits);
        projection[5] = -projection[5];
        VulkanStaticCamera::from_row_major_view_projection(view, projection)
            .filter(|camera| camera.is_finite())
            .ok_or(VulkanSmokeRendererError::InvalidStaticCamera {
                context: "Ngi32.dll RVA 0x7170: invalid view or projection",
            })
    }
}

pub(super) fn world_viewport(words: [u32; 6]) -> vk::Viewport {
    vk::Viewport {
        x: words[0] as f32 + 0.5,
        y: words[1] as f32 + 0.5,
        width: words[2] as f32,
        height: words[3] as f32,
        min_depth: f32::from_bits(words[4]),
        max_depth: f32::from_bits(words[5]),
    }
}

impl Ngi {
    // World3D.dll RVA 0x7cb0 @0x7e65 and 0x8310 @0x8576, camera notification.
    pub(in crate::ffi) fn notify_camera_pair_4fb60(&mut self, index: usize, game_ms: u32) -> u32 {
        if index == 0 && game_ms != 0 {
            self.terrain_view.cockpit_projection = None;
        }
        let pair = if index == 0 {
            &mut self.terrain_view.main
        } else {
            &mut self.terrain_view.instruments[index - 1]
        };
        let scratch = if index == 0 {
            [
                0,
                0x10054b53,
                0x100084c1,
                pair.owner_address.wrapping_add(4),
            ]
        } else {
            [0, 0, 0x10007db6, pair.owner_address.wrapping_add(4)]
        };
        let eax = pair.notify_4fb60(
            game_ms,
            game_ms,
            self.terrain_buffers.primitive_buffers[0],
            scratch,
            &mut self.terrain_view.stack,
            |listener, id, arg| notify_listener_4fb82(&self.heap, listener, id, arg),
            |r, stack| {
                assert!(
                    r != 0 && self.heap.word(r, 0x4fbf2) == RENDERER_VTABLE,
                    "Terrain.dll RVA 0x4fbf2: unknown renderer {r:#x}"
                );
                let (mut width, mut height, mut bpp, mut caps) = (0, 0, 0, 0);
                get_info_7fb0(
                    renderer_ref(&self.heap, r),
                    r,
                    &self.globals,
                    &self.heap,
                    &self.data.formats,
                    stack,
                    Some(&mut width),
                    Some(&mut height),
                    Some(&mut bpp),
                    Some(&mut caps),
                );
                [width, height, bpp, caps]
            },
        );
        if game_ms != 0 {
            eprintln!(
                "ngi32_coverage terrain_camera_binding component={:08x} reflection={:08x} renderer={:08x} buffer={:08x}",
                pair.component_address,
                pair.component[0x280 / 4],
                pair.component[0x21c / 4],
                pair.component[0x220 / 4],
            );
        }
        eprintln!(
            "ngi32_coverage terrain_camera_notify owner={:08x} arg={game_ms:08x} eax={eax:08x} rect={:08x?} projection={:08x?} sw={:04x} tw={:04x}",
            pair.owner_address,
            &pair.component[0x10 / 4..0x20 / 4],
            &pair.owner[0x13c / 4..=0x15c / 4],
            self.terrain_view.stack.status,
            self.terrain_view.stack.tags
        );
        eax
    }

    // Terrain.dll RVA 0x4ec60 @0x4edf0..0x4ee2e, acquire the camera's CShade
    // and shader interfaces.
    pub(in crate::ffi) fn bind_camera_shade_4edf0(
        &mut self,
        dx7: &mut Dx7,
        index: usize,
    ) -> Result<(), String> {
        if self.terrain_buffers.shade_flag_72048 == 0 {
            return Err("Terrain.dll RVA 0x4edf0: CShade is not published".into());
        }
        let shade = get_shade_27720(
            &mut (&mut *self, &mut *dx7),
            |(ngi, dx7)| (&mut **ngi, &mut **dx7),
            |_, _, _| {
                Err("Terrain.dll RVA 0x4edf0: CShade constructor is outside this call".into())
            },
        )?;
        let pair = match index {
            0 => &mut self.terrain_view.main,
            3 => &mut self.terrain_view.reflection,
            _ => &mut self.terrain_view.instruments[index - 1],
        };
        pair.owner[0x188 / 4] = shade;
        if shade == 0 || !self.heap.mapped(shade) {
            return Err(format!(
                "Terrain.dll RVA 0x4ee01: invalid CShade address {shade:#x}"
            ));
        }
        let vt = self.heap.word(shade, 0x4ee01);
        if vt != 0x10065108 {
            return Err(format!(
                "Terrain.dll RVA 0x4ee01: invalid CShade vtable {vt:#x}"
            ));
        }
        let eax = query_28790(
            &self.heap,
            shade,
            0x21,
            &mut pair.owner[0x18c / 4],
            |outer, _, _| panic!("Terrain.dll RVA 0x287a4: unknown CShade outer {outer:#x}"),
        );
        eprintln!(
            "ngi32_coverage terrain_camera_shade owner={:08x} shade={:08x} si={:08x} eax={eax:08x}",
            pair.owner_address,
            pair.owner[0x188 / 4],
            pair.owner[0x18c / 4]
        );
        let base = self.load_shader_14980(dx7, &mut None);
        if base == 0 || !self.heap.mapped(base) {
            return Err(format!(
                "Terrain.dll RVA 0x4ee1c: invalid shader address {base:#x}"
            ));
        }
        let vt = self.heap.word(base, 0x4ee1c);
        if vt != 0x100652a4 {
            return Err(format!(
                "Terrain.dll RVA 0x4ee1c: invalid shader vtable {vt:#x}"
            ));
        }
        let pair = match index {
            0 => &mut self.terrain_view.main,
            3 => &mut self.terrain_view.reflection,
            _ => &mut self.terrain_view.instruments[index - 1],
        };
        let eax = fparkan_terrain::shader::lifetime::query_2d390(
            base,
            4,
            Some(&mut pair.owner[0x190 / 4]),
        );
        eprintln!(
                "ngi32_coverage terrain_camera_shader owner={:08x} object={base:08x} shader={:08x} eax={eax:08x}",
                pair.owner_address, pair.owner[0x190 / 4]
            );
        Ok(())
    }

    // Ngi32.dll 0x7170, renderer slot +0x64. Only the independent camera
    // matrix is read via the heap while the renderer block is being edited.
    pub(in crate::ffi) fn set_terrain_view(
        &mut self,
        dx7: &mut Dx7,
        this: u32,
        flags: u32,
        desc: [u32; 25],
        matrix: Option<&[u32; 16]>,
    ) {
        assert_eq!(
            self.heap.word(this, 0x7170),
            RENDERER_VTABLE,
            "Ngi32.dll RVA 0x7170: invalid renderer vtable"
        );
        let mut renderer = *renderer_ref(&self.heap, this);
        let before = (std::env::var_os("FPARKAN_TRACE_SET_VIEW").as_deref()
            == Some(std::ffi::OsStr::new("1")))
        .then(|| {
            (
                self.terrain_view.stack,
                self.mxcsr,
                self.globals.hresult,
                self.globals.device,
            )
        });
        if let Some(matrix) = matrix {
            let bytes = matrix
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<_>>();
            self.heap.map_module(desc[5], bytes.into());
        }
        let eax = set_view_7170(
            &mut self.terrain_view.stack,
            &mut renderer,
            &mut self.globals,
            &self.data,
            &self.heap,
            dx7,
            this,
            &mut self.mxcsr,
            flags,
            &desc,
        );
        if matrix.is_some() {
            assert!(
                self.heap.modules.remove(&desc[5]).is_some(),
                "Ngi32.dll RVA 0x7170: missing mapped camera matrix"
            );
        }
        if let Some((stack, mx, hr, dev)) = before {
            let old = renderer_ref(&self.heap, this);
            let basis = (old[0x840 / 4].wrapping_sub(this) / 4) as usize;
            let basis2 = (renderer[0x840 / 4].wrapping_sub(this) / 4) as usize;
            let after = &self.terrain_view.stack;
            eprintln!(
                "ngi32_coverage terrain_set_view this={this:08x} flags={flags:08x} dev={dev:08x} hr={hr:08x} \
                 sw={:04x} tw={:04x} mx={mx:08x} st={:02x?} mode={:08x} r={:08x?} b={:08x?} d={desc:08x?} q={matrix:08x?} \
                 eax={eax:08x} hr2={:08x} sw2={:04x} tw2={:04x} mx2={:08x} st2={:02x?} mode2={:08x} r2={:08x?} b2={:08x?} \
                 vp={:08x?} view={:08x?} proj={:08x?}",
                stack.status,
                stack.tags,
                stack.st.as_flattened(),
                old[0x118 / 4],
                &old[0x18 / 4..=0x58 / 4],
                &old[basis..basis + 16],
                self.globals.hresult,
                after.status,
                after.tags,
                self.mxcsr,
                after.st.as_flattened(),
                renderer[0x118 / 4],
                &renderer[0x18 / 4..=0x58 / 4],
                &renderer[basis2..basis2 + 16],
                dx7.viewport(),
                dx7.transform(2),
                dx7.transform(3),
            );
        }
        *renderer_mut(&mut self.heap, this) = renderer;
    }

    // Control.dll RVA 0x238b0 @0x2393d..0x2398e. The adapter uses one Terrain
    // owner for the active main view. Keep its own projection for the next
    // view without a cockpit camera device.
    pub(super) fn update_cockpit_projection(
        &mut self,
        selected: Option<CockpitTerrainProjection>,
    ) -> Result<(), VulkanSmokeRendererError> {
        let view = &mut self.terrain_view;
        let pair = &mut view.main;
        if pair.owner_address == 0 {
            if selected.is_some() {
                return Err(VulkanSmokeRendererError::InvariantViolation {
                    context: "Control.dll RVA 0x23947: missing Terrain camera owner",
                });
            }
            view.cockpit_projection = None;
            return Ok(());
        }
        let active = view.cockpit_projection;
        if selected == active.map(|active| active.source) {
            return Ok(());
        }

        let Some(source) = selected else {
            let [near, far, fov, near_corner, scalar, component_fov] =
                active.unwrap().saved_main_projection;
            pair.owner[0x148 / 4..0x154 / 4].copy_from_slice(&[near, far, fov]);
            pair.owner[0x15c / 4] = near_corner;
            pair.owner[0x180 / 4] = scalar;
            pair.component[0x234 / 4] = component_fov;
            view.cockpit_projection = None;
            return Ok(());
        };

        let saved_main_projection = active.map_or_else(
            || {
                [
                    pair.owner[0x148 / 4],
                    pair.owner[0x14c / 4],
                    pair.owner[0x150 / 4],
                    pair.owner[0x15c / 4],
                    pair.owner[0x180 / 4],
                    pair.component[0x234 / 4],
                ]
            },
            |active| active.saved_main_projection,
        );
        camera::set_scalar_4fae0(&mut pair.owner, source.words[2], &mut view.stack);
        let mut descriptor = [0; 8];
        buffering_camera::camera_get_projection_4f5f0(
            &mut pair.owner,
            pair.component_address,
            &pair.component,
            &mut descriptor,
            &mut view.stack,
            &mut (),
            &mut report_uninitialized,
        );
        descriptor[3..6].copy_from_slice(&source.words);
        buffering_camera::camera_set_projection_4f5a0(
            &mut pair.owner,
            pair.component_address,
            &mut pair.component,
            &descriptor,
            &mut view.stack,
            &mut (),
            &mut report_uninitialized,
        );
        view.cockpit_projection = Some(ActiveCockpitProjection {
            source,
            saved_main_projection,
        });
        Ok(())
    }

    // Prepare the standalone camera and its initialized child component.
    pub(super) fn prepare_terrain_camera(
        &mut self,
        matrix: Option<&[u32; 16]>,
        fov: u32,
        rect: [u32; 4],
        window: Option<[u32; 5]>,
    ) {
        let pair = &mut self.terrain_view.main;
        if let Some(matrix) = matrix {
            pair.owner[0x60 / 4..0xa0 / 4].copy_from_slice(matrix);
        }
        pair.matrix_present = matrix.is_some();

        buffering_camera::camera_set_rect_4efa0(
            &mut pair.component,
            &rect,
            &mut (),
            &mut report_uninitialized,
        );
        if self.terrain_view.cockpit_projection.is_none() || pair.component[0x234 / 4] != fov {
            buffering_camera::set_fov_4d7b0(
                &mut pair.component,
                fov,
                &mut (),
                &mut report_uninitialized,
            );
        }
        if let Some(window) = window {
            buffering_camera::set_mode_4d780(
                &mut pair.component,
                2,
                &mut (),
                &mut report_uninitialized,
            );
            buffering_camera::set_window_4d7f0(&mut pair.component, &window);
        } else {
            buffering_camera::set_mode_4d780(
                &mut pair.component,
                0,
                &mut (),
                &mut report_uninitialized,
            );
        }
    }

    #[cfg(test)]
    pub(super) fn terrain_camera(
        &mut self,
        dx7: &mut Dx7,
        matrix: Option<&[u32; 16]>,
        fov: u32,
        rect: [u32; 4],
        window: Option<[u32; 5]>,
    ) -> u32 {
        self.prepare_terrain_camera(matrix, fov, rect, window);
        let mut pair = self.terrain_view.main;
        let refs = self.submit_camera_pair(dx7, &mut pair);
        self.terrain_view.main = pair;
        refs
    }

    // Terrain.dll RVA 0x4d3d0, submit the prepared owner/component pair.
    pub(in crate::ffi) fn submit_camera_pair(
        &mut self,
        dx7: &mut Dx7,
        pair: &mut CameraPair,
    ) -> u32 {
        let owner_address = pair.owner_address;
        let matrix_present = pair.matrix_present;
        let component = &pair.component;
        let component_address = pair.component_address;
        let mut desc = [0; 25];
        let mut stack = self.terrain_view.stack;
        let refs = buffering_camera::render_4d3d0(
            component,
            component_address,
            &mut desc,
            &mut stack,
            &mut (&mut *self, dx7, &mut pair.owner),
            &mut report_uninitialized,
            |(_, _, owner), provider, selector, out| {
                CameraPair::query_matrix_provider(
                    owner,
                    owner_address,
                    matrix_present,
                    provider,
                    selector,
                    out,
                )
            },
            |(ngi, _, _)| ngi_startup::get_3d_render(&mut ngi.heap, &mut ngi.drivers),
            |(ngi, dx7, owner), this, flags, desc, stack| {
                let words = (desc[5] != 0).then(|| {
                    if desc[5] == component_address.wrapping_add(0x240) {
                        (&component[0x240 / 4..0x280 / 4]).try_into().unwrap()
                    } else {
                        let index = desc[5].wrapping_sub(owner_address) as usize / 4;
                        (&owner[index..index + 16]).try_into().unwrap()
                    }
                });
                ngi.terrain_view.stack = *stack;
                ngi.set_terrain_view(dx7, this, flags, *desc, words);
                *stack = ngi.terrain_view.stack;
            },
            |(ngi, dx7, _), this| ngi.release_terrain_renderer(dx7, this),
        );
        self.terrain_view.stack = stack;
        refs
    }

    // Terrain.dll RVA 0x265a0, count check and camera prologue/epilogue.
    fn terrain_type0_view_265a0(
        &mut self,
        dx7: &mut Dx7,
        layer: u32,
        count: u32,
    ) -> Option<WorldView> {
        if count == 0 {
            return None;
        }
        let view = self.begin_terrain_layer(dx7, layer);
        self.end_terrain_layer(dx7, layer);
        Some(view)
    }

    // Terrain.dll RVA 0x25880, count check and camera prologue/epilogue.
    fn terrain_type1_view_25880(
        &mut self,
        dx7: &mut Dx7,
        layer: u32,
        count: u32,
    ) -> Option<WorldView> {
        if count == 0 {
            return None;
        }
        let view = self.begin_terrain_layer(dx7, layer);
        self.end_terrain_layer(dx7, layer);
        Some(view)
    }

    // Terrain.dll RVA 0x255c0, count check and camera prologue/epilogue.
    pub(super) fn terrain_type2_view_255c0(
        &mut self,
        dx7: &mut Dx7,
        layer: u32,
        count: u32,
    ) -> Option<WorldView> {
        if count == 0 {
            return None;
        }
        let view = self.begin_terrain_layer(dx7, layer);
        self.end_terrain_layer(dx7, layer);
        Some(view)
    }

    // Terrain.dll RVA 0x25c10, count check and camera prologue/epilogue.
    fn terrain_type3_view_25c10(
        &mut self,
        dx7: &mut Dx7,
        layer: u32,
        count: u32,
    ) -> Option<WorldView> {
        if count == 0 {
            return None;
        }
        let view = self.begin_terrain_layer(dx7, layer);
        self.end_terrain_layer(dx7, layer);
        Some(view)
    }

    // Terrain.dll RVA 0x1e870, scene row 12.
    pub(super) fn terrain_scene_12<C>(
        &mut self,
        context: &mut C,
        dx7: fn(&mut C) -> &mut Dx7,
        clear: impl FnOnce(&mut C, &mut Ngi, Option<[i32; 4]>),
        layer: u32,
        use_reflections: u32,
        count: u32,
    ) -> Option<WorldView> {
        assert_eq!(
            self.heap.word(layer, 0x1e870),
            0x10064ca4,
            "Terrain.dll RVA 0x1e870: invalid layer vtable"
        );
        let mut call = (self, context, None);
        render_1e870(
            &mut call,
            use_reflections,
            |(ngi, context, _), rect| clear(context, ngi, rect),
            |(ngi, context, result)| {
                *result = ngi.terrain_type2_view_255c0(dx7(context), layer, count);
            },
        );
        call.2
    }

    // Terrain.dll RVA 0x4d570, 0x4d591..0x4d5b8: both manager walks.
    // Only layer camera prologues, epilogues and the row 12 Clear are ported here.
    pub(super) fn terrain_layer_views<C>(
        &mut self,
        context: &mut C,
        dx7: fn(&mut C) -> &mut Dx7,
        mut clear: impl FnMut(&mut C, &mut Ngi, Option<[i32; 4]>),
        owner: u32,
        use_reflections: u32,
        pending: &mut [u32; 18],
    ) -> [Option<WorldView>; 18] {
        assert_eq!(
            self.heap.word(owner, 0x4d591),
            0x10064df0,
            "Terrain.dll RVA 0x4d591: invalid primitive buffer vtable"
        );
        let mut views = std::array::from_fn(|_| None);
        let mut call = (&mut *self, &mut *context, &mut *pending, &mut views);
        for selector in [0, 1] {
            render_1ea40(
                &mut call,
                |(ngi, _, _, _)| &mut ngi.heap,
                owner,
                selector,
                |(ngi, context, pending, views), layer, edi| {
                    let index = edi as usize + if selector == 0 { 0 } else { 4 };
                    let vtable = ngi.heap.word(layer, 0x1ea40);
                    assert_eq!(
                        vtable,
                        vtable_for_type(ngi.heap.word(layer.wrapping_add(4), 0x1ea40)),
                        "Terrain.dll RVA 0x1ea40: invalid layer vtable"
                    );
                    let count = *pending
                        .get(index)
                        .expect("Terrain.dll RVA 0x1ea40: unknown layer index");
                    views[index] = match vtable {
                        0x10064cd4 => ngi.terrain_type0_view_265a0(dx7(context), layer, count),
                        0x10064d34 => ngi.terrain_type1_view_25880(dx7(context), layer, count),
                        0x10064d04 => ngi.terrain_type3_view_25c10(dx7(context), layer, count),
                        0x10064d64 => ngi.terrain_type2_view_255c0(dx7(context), layer, count),
                        0x10064ca4 => {
                            assert_eq!(
                                index, 16,
                                "Terrain.dll RVA 0x1e870: incorrect scene layer index"
                            );
                            ngi.terrain_scene_12(
                                &mut **context,
                                dx7,
                                &mut clear,
                                layer,
                                use_reflections,
                                count,
                            )
                        }
                        _ => panic!("Terrain.dll RVA 0x1ea40: unknown layer vtable {vtable:#x}"),
                    };
                },
                |(ngi, _, pending, _), layer, edi| {
                    let index = edi as usize + if selector == 0 { 0 } else { 4 };
                    assert_eq!(
                        ngi.heap.word(layer, 0x1ea40),
                        vtable_for_type(ngi.heap.word(layer.wrapping_add(4), 0x1ea40)),
                        "Terrain.dll RVA 0x1ea40: invalid layer vtable for clear"
                    );
                    *pending
                        .get_mut(index)
                        .expect("Terrain.dll RVA 0x1ea40: unknown layer index for clear") = 0;
                },
            );
        }
        views
    }

    // Terrain.dll RVA 0x265a0, camera epilogue at 0x267d5..0x2680a,
    // type 2 RVA 0x255c0 epilogue at 0x25834..0x25869, and sorted rows
    // RVA 0x25880 and 0x25c10 epilogues at 0x25af4..0x25b29 and 0x264c0..0x264f5.
    pub(super) fn end_terrain_layer(&mut self, dx7: &mut Dx7, layer: u32) {
        let this = self.heap.word(layer.wrapping_add(0x98), 0x267d5);
        let words = self
            .heap
            .blocks
            .get_mut(&layer)
            .expect("Terrain.dll RVA 0x267d5: missing layer");
        words[7 + 1] = words[32];
        words[7 + 2] = words[33];
        words[7 + 19] = words[34];
        words[7 + 20] = words[35];
        let desc = words[7..32].try_into().unwrap();
        self.set_terrain_view(dx7, this, 8, desc, None);
    }
}
