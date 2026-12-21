use super::{
    cockpit_dial::{append_range, atlas_material},
    environment_vertex_with_alpha, quad_indices, EnvironmentGpuRange, StaticPreviewScene,
    VulkanSmokeRenderer, VulkanStaticMesh, VulkanStaticVertex,
};
use fparkan_runtime::{cockpit_indicators::CockpitIndicators, RemoteWarbotControl};
use fparkan_x87::{
    fild32, fld32, fmul, fst32,
    ngi32::draw::draw,
    ngi32::texture::Texture,
    services::{scale_x_4a80, scale_y_4a90},
    X87Stack,
};
use std::cell::Cell;

// iron3d+0x3f6xx: left edge of each frame in 640×480 coordinates.
const FRAME_X: [i32; 8] = [222, 240, 258, 280, 344, 366, 384, 402];
const FRAME_SRC_X: [u32; 3] = [202, 220, 238];
// iron3d+0x3f0d0: the danger icon uses ui_menu3, the others use ui_menu.
const ICON_SRC: [[u32; 2]; 8] = [
    [97, 126],
    [238, 222],
    [239, 126],
    [223, 142],
    [180, 27],
    [113, 94],
    [113, 110],
    [81, 94],
];
const DANGER_INDEX: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Lamp {
    Off,
    On,
    Red,
}

impl Lamp {
    fn from_active(active: bool) -> Self {
        if active {
            Self::On
        } else {
            Self::Off
        }
    }

    fn color(self) -> u32 {
        match self {
            Self::Off => 0xff80_8080,
            Self::On => 0xffff_ffff,
            Self::Red => 0xffff_0000,
        }
    }
}

// iron3d.dll RVA 0x3f4b0, partial. RVA 0x62df0 clears the danger flag on timeout.
fn lamps(
    state: CockpitIndicators,
    infrared: bool,
    risk_since: Option<u32>,
    clock_ms: u32,
) -> [Lamp; 8] {
    let mut lamps = [Lamp::Off; 8];
    lamps[0] = Lamp::from_active(state.self_repair);
    lamps[1] = Lamp::from_active(infrared);
    lamps[2] = Lamp::from_active(state.camouflage);
    lamps[3] = Lamp::from_active(state.onsite);
    if risk_since.is_some_and(|start| clock_ms.wrapping_sub(start) <= 3_000) {
        lamps[DANGER_INDEX] = Lamp::Red;
    }
    let mode = match state.control {
        RemoteWarbotControl::Manual => 5,
        RemoteWarbotControl::AutoGunner => 6,
        RemoteWarbotControl::Autopilot => 7,
    };
    lamps[mode] = Lamp::On;
    lamps
}

pub(super) struct CockpitStatusHud {
    frames: EnvironmentGpuRange,
    main_icons: EnvironmentGpuRange,
    danger_icon: EnvironmentGpuRange,
    risk_since: Option<u32>,
}

impl CockpitStatusHud {
    // iron3d.dll RVA 0x3f0d0, partial. Three frames and eight atlas regions.
    pub(super) fn load(preview: &mut StaticPreviewScene) -> Result<Self, String> {
        let frames = atlas_material(preview)?;
        let icons = atlas_material(preview)?;
        let danger = atlas_material(preview)?;
        Ok(Self {
            frames: append_range(preview, frames, 32, quad_indices(8)?)?,
            main_icons: append_range(preview, icons, 28, quad_indices(7)?)?,
            danger_icon: append_range(preview, danger, 4, quad_indices(1)?)?,
            risk_since: None,
        })
    }

    // iron3d.dll RVA 0x639a0, partial. Rejected exit sets +0x31 and timestamps +0x2c.
    pub(super) fn note_exit_result(&mut self, clock_ms: u32, rejected: bool) {
        self.risk_since = rejected.then_some(clock_ms);
    }

    // iron3d.dll RVA 0x3f0d0 @0x3f1b6, @0x3f22b, @0x3f2a3: caller stand-in for atlas bindings.
    pub(super) fn services_bindings(&self) -> [(usize, &'static [u8]); 3] {
        [
            (self.frames.material_index, b"page6"),
            (self.main_icons.material_index, b"ui_menu"),
            (self.danger_icon.material_index, b"ui_menu3"),
        ]
    }

    pub(super) fn ranges(&self) -> [usize; 3] {
        [
            self.frames.range_index,
            self.main_icons.range_index,
            self.danger_icon.range_index,
        ]
    }

    // iron3d.dll RVA 0x3f5d0, partial. Draws one frame and one tinted icon per call.
    pub(super) fn draw(
        &self,
        renderer: &mut VulkanSmokeRenderer,
        mesh: &mut VulkanStaticMesh,
        viewport: [f32; 2],
        state: Option<CockpitIndicators>,
        infrared: bool,
        clock_ms: u32,
    ) -> Result<(), String> {
        for (range, count) in self.ranges().into_iter().zip([48, 42, 6]) {
            renderer
                .set_draw_range_index_count(range, if state.is_some() { count } else { 0 })
                .map_err(|error| error.to_string())?;
        }
        let Some(state) = state else { return Ok(()) };
        self.write_vertices(
            &mut mesh.vertices,
            viewport,
            renderer.display_mode()?,
            lamps(state, infrared, self.risk_since, clock_ms),
        )
    }

    fn write_vertices(
        &self,
        vertices: &mut [VulkanStaticVertex],
        viewport: [f32; 2],
        mode: &[u32; 6],
        lamps: [Lamp; 8],
    ) -> Result<(), String> {
        let scale = display_scales(mode);
        let ndc_scale = viewport.map(|edge| 2.0 / edge);
        let mut renderer = [0; 212];
        renderer[208] = u32::MAX;
        renderer[93] = u32::MAX;
        renderer[207] = u32::MAX;
        let mut hresult = 0;
        let mut stack = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        // The HUD atlases are selected whole and have no Page records.
        let mut texture: Texture = [0; 24];
        texture[12] = u32::MAX;
        let mut submit = |texture_id, rect, atlas_rect, color| {
            renderer[26] = texture_id;
            let mut input = tl_quad(rect, atlas_rect, scale, color);
            let mut output = None;
            let error = Cell::new(None);
            const E_INVALIDARG: u32 = 0x8007_0057;
            let result = draw(
                &mut renderer,
                true,
                &mut hresult,
                &mut stack,
                &texture,
                &[],
                5,
                0xc,
                &mut input,
                4,
                &[],
                0,
                |state, value| match (state, value) {
                    // The Vulkan screen-TL pipeline is unlit with culling off and clipping on.
                    (0x89, 0) | (0x16, 1) | (0x88, 1) => 0,
                    _ => {
                        error.set(Some(format!(
                            "Ngi32.dll RVA 0x75e0: unexpected render state ({state:#x}, {value:#x})"
                        )));
                        E_INVALIDARG
                    }
                },
                |primitive, format, submitted, count, flags| {
                    let (5, 0x1c4, [lt, lb, rt, rb], 4, 0) =
                        (primitive, format, submitted, count, flags)
                    else {
                        error.set(Some(format!(
                            "Ngi32.dll RVA 0x75e0: unexpected draw ({primitive:#x}, {format:#x}, {} vertices, {count}, {flags:#x})",
                            submitted.len()
                        )));
                        return E_INVALIDARG;
                    };
                    output = Some([lt, lb, rt, rb].map(|vertex| {
                        let [x, y, z, _, diffuse, _, u, v] = *vertex;
                        let channel = |shift: u32| ((diffuse >> shift) & 0xff) as f32 / 255.0;
                        environment_vertex_with_alpha(
                            [
                                f32::from_bits(x) * ndc_scale[0] - 1.0,
                                f32::from_bits(y) * ndc_scale[1] - 1.0,
                                f32::from_bits(z),
                            ],
                            [channel(16), channel(8), channel(0)],
                            channel(24),
                            [f32::from_bits(u), f32::from_bits(v)],
                        )
                    }));
                    0
                },
                |_, _, _, _, _, _, _| {
                    error.set(Some("Ngi32.dll RVA 0x75e0: unexpected indexed draw".into()));
                    E_INVALIDARG
                },
            );
            if let Some(error) = error.into_inner() {
                return Err(error);
            }
            if result != 0 {
                return Err(format!("Ngi32.dll RVA 0x75e0: HRESULT {result:#010x}"));
            }
            output.ok_or_else(|| "Ngi32.dll RVA 0x75e0: no submitted vertices".to_string())
        };

        // iron3d.dll RVAs 0x3f64b and 0x3f68e submit the frame and then its icon.
        for (index, lamp) in lamps.into_iter().enumerate() {
            let x = FRAME_X[index];
            let start = self.frames.vertex_start + index * 4;
            vertices[start..start + 4].copy_from_slice(&submit(
                1,
                [x, 459, 18, 25],
                [FRAME_SRC_X[lamp as usize], 154, 17, 20],
                0xffff_ffff,
            )?);

            let (texture_id, start) = if index == DANGER_INDEX {
                (3, self.danger_icon.vertex_start)
            } else {
                let slot = index - usize::from(index > DANGER_INDEX);
                (2, self.main_icons.vertex_start + slot * 4)
            };
            let [u, v] = ICON_SRC[index];
            vertices[start..start + 4].copy_from_slice(&submit(
                texture_id,
                [x + 1, 463, 15, 15],
                [u, v, 15, 15],
                lamp.color(),
            )?);
        }
        Ok(())
    }
}

fn display_scales(mode: &[u32; 6]) -> [f32; 2] {
    let mut stack = X87Stack::EMPTY;
    scale_x_4a80(&mut stack, mode);
    let x = stack.fstp_m32();
    scale_y_4a90(&mut stack, mode);
    let y = stack.fstp_m32();
    [x, y].map(f32::from_bits)
}

// iron3d.dll RVAs 0x8fbc0 and 0x8fa80 prepare an unrotated strip in the full atlas.
fn tl_quad(
    [left, top, width, height]: [i32; 4],
    [u, v, tex_width, tex_height]: [u32; 4],
    [scale_x, scale_y]: [f32; 2],
    diffuse: u32,
) -> [[u32; 8]; 4] {
    let x = [left, left + width].map(|edge| fst32(fmul(fild32(edge), fld32(scale_x))).to_bits());
    let y = [top, top + height].map(|edge| fst32(fmul(fild32(edge), fld32(scale_y))).to_bits());
    let [u0, v0] = [(u as f32 + 0.5) / 256.0, (v as f32 + 0.5) / 256.0];
    let [u1, v1] = [
        (u + tex_width) as f32 / 256.0,
        (v + tex_height) as f32 / 256.0,
    ];
    [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(i, j)| {
        [
            x[i],
            y[j],
            0,
            0x3f80_0000,
            diffuse,
            0xff00_0000,
            [u0, u1][i].to_bits(),
            [v0, v1][j].to_bits(),
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fparkan_x87::services::set_dimensions;
    use std::cell::RefCell;

    #[test]
    fn first_frame_matches_the_gog_tl_draw() {
        let mut mode = [0; 6];
        let mut stack = X87Stack::EMPTY;
        set_dimensions(&mut stack, &mut mode, 800, 600, 32);
        let scale = display_scales(&mode);
        assert_eq!(scale.map(f32::to_bits), [0x3fa0_0000, 0x3fa0_0001]);
        let mut vertices = tl_quad([222, 459, 18, 25], [202, 154, 17, 20], scale, 0xffff_ffff);
        let expected = [
            [0x438a_c000, 0x440f_7001, 0x3f4a_8000, 0x3f1a_8000],
            [0x438a_c000, 0x4417_4001, 0x3f4a_8000, 0x3f2e_0000],
            [0x4396_0000, 0x440f_7001, 0x3f5b_0000, 0x3f1a_8000],
            [0x4396_0000, 0x4417_4001, 0x3f5b_0000, 0x3f2e_0000],
        ]
        .map(|[x, y, u, v]| [x, y, 0, 0x3f80_0000, 0xffff_ffff, 0xff00_0000, u, v]);
        assert_eq!(vertices, expected);

        set_dimensions(&mut stack, &mut mode, 1280, 1024, 32);
        let scale = display_scales(&mode);
        assert_eq!(scale.map(f32::to_bits), [0x4000_0000, 0x4008_8889]);
        let larger = tl_quad([222, 459, 18, 25], [202, 154, 17, 20], scale, 0xffff_ffff);
        assert_eq!(
            larger.map(|vertex| vertex[1]),
            [0x4474_ccce, 0x4481_1112, 0x4474_ccce, 0x4481_1112]
        );

        let mut renderer = [0; 212];
        renderer[26] = 1;
        renderer[208] = u32::MAX;
        renderer[93] = u32::MAX;
        renderer[207] = u32::MAX;
        let mut texture: Texture = [0; 24];
        texture[12] = u32::MAX;
        let mut hresult = 0;
        let mut stack = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        let mut draw_count = 0;
        for expected_states in [&[(0x89, 0), (0x16, 1), (0x88, 1)][..], &[]] {
            let states = RefCell::new(Vec::new());
            let result = draw(
                &mut renderer,
                true,
                &mut hresult,
                &mut stack,
                &texture,
                &[],
                5,
                0xc,
                &mut vertices,
                4,
                &[],
                0,
                |state, value| {
                    states.borrow_mut().push((state, value));
                    0
                },
                |primitive, format, submitted, count, flags| {
                    assert_eq!((primitive, format, count, flags), (5, 0x1c4, 4, 0));
                    assert_eq!(states.borrow().as_slice(), expected_states);
                    assert_eq!(submitted, expected);
                    draw_count += 1;
                    0
                },
                |_, _, _, _, _, _, _| panic!("expected DrawPrimitive at slot 0x64"),
            );
            assert_eq!((result, hresult), (0, 0));
        }
        assert_eq!(draw_count, 2);
    }

    #[test]
    fn writes_the_submitted_strip_into_the_vulkan_atlas_ranges() {
        let range = |range_index, vertex_start, vertex_capacity| EnvironmentGpuRange {
            range_index,
            vertex_start,
            vertex_capacity,
            material_index: range_index,
        };
        let hud = CockpitStatusHud {
            frames: range(0, 0, 32),
            main_icons: range(1, 32, 28),
            danger_icon: range(2, 60, 4),
            risk_since: None,
        };
        let mut vertices = [environment_vertex_with_alpha([0.0; 3], [0.0; 3], 0.0, [0.0; 2]); 64];
        let mut lamps = [Lamp::Off; 8];
        lamps[DANGER_INDEX] = Lamp::Red;
        lamps[5] = Lamp::On;
        let mut mode = [0; 6];
        let mut stack = X87Stack::EMPTY;
        set_dimensions(&mut stack, &mut mode, 800, 600, 32);
        hud.write_vertices(&mut vertices, [800.0, 600.0], &mode, lamps)
            .unwrap();

        let first = <&[_; 4]>::try_from(&vertices[..4]).unwrap();
        assert_eq!(
            first.map(|vertex| vertex.position.map(f32::to_bits)),
            [
                [0xbe9c_ccce, 0x3f69_999e, 0],
                [0xbe9c_ccce, 0x3f82_2224, 0],
                [0xbe80_0000, 0x3f69_999e, 0],
                [0xbe80_0000, 0x3f82_2224, 0],
            ]
        );
        assert_eq!(
            first.map(|vertex| vertex.uv.map(f32::to_bits)),
            [
                [0x3f4a_8000, 0x3f1a_8000],
                [0x3f4a_8000, 0x3f2e_0000],
                [0x3f5b_0000, 0x3f1a_8000],
                [0x3f5b_0000, 0x3f2e_0000],
            ]
        );
        assert_eq!(quad_indices(1).unwrap(), [0, 1, 2, 2, 1, 3]);
        for vertex in &vertices[..32] {
            assert_eq!(vertex.color.map(f32::to_bits), [0x3f80_0000; 3]);
        }
        // Main icon 5 follows main icon 3 in the range, and icon 4 uses ui_menu3.
        let gray = [0x3f00_8081; 3];
        let white = [0x3f80_0000; 3];
        let red = [0x3f80_0000, 0, 0];
        for (icon, (uv, color)) in vertices[32..].chunks_exact(4).zip([
            ([97.5, 126.5], gray),
            ([238.5, 222.5], gray),
            ([239.5, 126.5], gray),
            ([223.5, 142.5], gray),
            ([113.5, 94.5], white),
            ([113.5, 110.5], gray),
            ([81.5, 94.5], gray),
            ([180.5, 27.5], red),
        ]) {
            assert_eq!(icon[0].uv, uv.map(|value| value / 256.0));
            assert!(icon
                .iter()
                .all(|vertex| vertex.color.map(f32::to_bits) == color));
        }
        assert!(vertices
            .iter()
            .all(|vertex| vertex.overlay_alpha.to_bits() == 0x3f80_0000));
    }

    #[test]
    fn marks_the_active_control_mode_and_expires_the_risk_warning() {
        let state = CockpitIndicators {
            self_repair: true,
            camouflage: false,
            onsite: false,
            control: RemoteWarbotControl::AutoGunner,
        };
        assert_eq!(
            lamps(state, true, Some(100), 3_100),
            [
                Lamp::On,
                Lamp::On,
                Lamp::Off,
                Lamp::Off,
                Lamp::Red,
                Lamp::Off,
                Lamp::On,
                Lamp::Off
            ],
        );
        assert_eq!(
            lamps(state, false, Some(100), 3_101)[DANGER_INDEX],
            Lamp::Off
        );
    }
}
