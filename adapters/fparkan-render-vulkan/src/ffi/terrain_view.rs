//! Terrain camera calls on the live Ngi32 renderer and their D3D7 outputs.

use ash::vk;
use fparkan_terrain::camera_layer::{init_scene_layers_27350, init_world_layers_27260, Layer};
use fparkan_x87::ngi32::create::{renderer_mut, renderer_ref, RENDERER_VTABLE};
use fparkan_x87::ngi32::render::get_camera_73f0;
use fparkan_x87::ngi32::view::set_view_7170;
use fparkan_x87::X87Stack;

use super::dx7::Dx7;
use super::ngi_com::Ngi;
use super::ngi_startup;
use super::{VulkanSmokeRendererError, VulkanStaticCamera};

const MATRIX_ADDRESS: u32 = 0x5fff_0000;

pub(super) struct TerrainView {
    pub(super) layers: [Layer; 18],
    stack: X87Stack,
}

impl TerrainView {
    pub(super) fn new() -> Self {
        let mut world_layers = [[0; 6]; 4];
        init_world_layers_27260(&mut world_layers);
        let mut scene_layers = [[0; 6]; 14];
        scene_layers[0][0] = 2;
        init_scene_layers_27350(&mut scene_layers);
        Self {
            layers: std::array::from_fn(|index| {
                let params = if index < 4 {
                    world_layers[index]
                } else {
                    scene_layers[index - 4]
                };
                Layer::from_params(params)
            }),
            stack: X87Stack::EMPTY,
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
    // Ngi32.dll 0x7170, renderer slot +0x64. Only the independent camera
    // matrix is read via the heap while the renderer block is being edited.
    fn set_terrain_view(
        &mut self,
        dx7: &mut Dx7,
        this: u32,
        flags: u32,
        mut desc: [u32; 25],
        matrix: Option<&[u32; 16]>,
    ) {
        assert_eq!(
            self.heap.word(this, 0x7170),
            RENDERER_VTABLE,
            "Ngi32.dll RVA 0x7170: invalid renderer vtable"
        );
        let mut renderer = *renderer_ref(&self.heap, this);
        desc[5] = if let Some(matrix) = matrix {
            let bytes = matrix
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<_>>();
            self.heap.map_module(MATRIX_ADDRESS, bytes.into());
            MATRIX_ADDRESS
        } else {
            0
        };
        set_view_7170(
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
                self.heap.modules.remove(&MATRIX_ADDRESS).is_some(),
                "Ngi32.dll RVA 0x7170: missing mapped camera matrix"
            );
        }
        *renderer_mut(&mut self.heap, this) = renderer;
    }

    // Terrain.dll RVA 0x4d3d0, camera caller subset through 0x4d4be.
    // `window` is supplied only when the camera's mode is 2.
    pub(super) fn terrain_camera(
        &mut self,
        dx7: &mut Dx7,
        matrix: Option<&[u32; 16]>,
        fov: u32,
        rect: [u32; 4],
        window: Option<[u32; 5]>,
    ) {
        let mut desc = [0; 25];
        desc[..5].copy_from_slice(&[100, 0x40a00000, 0x442f0000, fov, 0]);
        desc[15..21].copy_from_slice(&[
            rect[0],
            rect[1],
            rect[2].wrapping_sub(rect[0]),
            rect[3].wrapping_sub(rect[1]),
            0,
            0x3f800000,
        ]);
        let flags = if let Some(window) = window {
            desc[21..25].copy_from_slice(&window[..4]);
            desc[3] = window[4];
            0x1a
        } else {
            0xb
        };
        let this = ngi_startup::get_3d_render(&mut self.heap, &mut self.drivers);
        if this != 0 {
            self.set_terrain_view(dx7, this, flags, desc, matrix);
            self.release_terrain_renderer(dx7, this);
        }
    }

    // Terrain.dll RVA 0x1ea40, nonempty scene rows 9 and 10 in table order.
    pub(super) fn terrain_near_views(
        &mut self,
        dx7: &mut Dx7,
        nonempty: [bool; 2],
    ) -> Result<[Option<WorldView>; 2], VulkanSmokeRendererError> {
        let views = std::array::from_fn(|row| {
            nonempty[row].then(|| {
                let view = self.begin_terrain_layer(dx7, 13 + row, None);
                self.end_terrain_layer(dx7, 13 + row);
                view
            })
        });
        if let [Some(first), Some(second)] = &views {
            if first != second {
                return Err(VulkanSmokeRendererError::InvariantViolation {
                    context: "Terrain.dll RVA 0x1ea40: near layer camera snapshots differ",
                });
            }
        }
        Ok(views)
    }

    // Terrain.dll RVA 0x25490, camera operations at 0x254a4..0x25563,
    // and the equivalent camera operations of the other layer types.
    pub(super) fn begin_terrain_layer(
        &mut self,
        dx7: &mut Dx7,
        index: usize,
        window: Option<[u32; 5]>,
    ) -> WorldView {
        let this = self.world_renderer;
        let vtable = self.heap.word(this, 0x73f0);
        assert_eq!(
            vtable, RENDERER_VTABLE,
            "Ngi32.dll RVA 0x73f0: invalid renderer vtable"
        );
        let renderer = renderer_ref(&self.heap, this);
        let layer = &mut self.terrain_view.layers[index];
        assert_eq!(
            layer.vtable,
            Layer::vtable_for_type(layer.params[0]),
            "Terrain.dll RVA 0x254cf: invalid layer vtable"
        );
        get_camera_73f0(renderer, vtable, &mut layer.desc);
        layer.saved = [layer.desc[1], layer.desc[2], layer.desc[19], layer.desc[20]];
        layer.desc[1] = layer.params_1e330()[1];
        layer.desc[2] = layer.params_1e330()[2];
        layer.desc[19] = layer.params_1e330()[3];
        layer.desc[20] = layer.params_1e330()[4];
        let flags = if let Some(window) = window {
            layer.desc[21..25].copy_from_slice(&window[..4]);
            layer.desc[3] = window[4];
            0x18
        } else {
            9
        };
        let desc = layer.desc;
        self.set_terrain_view(dx7, this, flags, desc, None);
        WorldView::from_dx7(dx7)
    }

    // Terrain.dll RVA 0x265a0, camera epilogue at 0x267d5..0x2680a,
    // and type 2 RVA 0x255c0 epilogue at 0x25834..0x25869.
    pub(super) fn end_terrain_layer(&mut self, dx7: &mut Dx7, index: usize) {
        let layer = &mut self.terrain_view.layers[index];
        layer.desc[1] = layer.saved[0];
        layer.desc[2] = layer.saved[1];
        layer.desc[19] = layer.saved[2];
        layer.desc[20] = layer.saved[3];
        let desc = layer.desc;
        self.set_terrain_view(dx7, self.world_renderer, 8, desc, None);
    }
}
