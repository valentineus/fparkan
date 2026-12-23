use fparkan_terrain::settings;
use fparkan_world::game_settings::SettingsTable;

use super::World3dSystem;

// World3D.dll RVA 0x14ccf, the address of the pointer slot for the dynamic
// settings object, used here only as the route ID; it is never dereferenced.
const WORLD3D_SETTINGS: u32 = 0x10795128;
// Terrain.dll RVA 0x38449, the settings object at its preferred VA.
const TERRAIN_SETTINGS: u32 = 0x10072c30;

impl World3dSystem {
    // iron3d.dll RVA 0x61800, the settings calls at 0x61be0..0x61c9a for
    // the two sections used here. Other input, sound and subsystem options
    // remain outside this part of the caller.
    pub(crate) fn options_61800(
        &mut self,
        render_quality: i32,
        emboss_bump: i32,
        embm: i32,
        reflections: bool,
    ) {
        let mut table = SettingsTable::new_a150();
        table.register_a640(10, WORLD3D_SETTINGS, |_, _, _| {
            panic!("World3D.dll RVA 0x28e0: Too many Settings")
        });
        table.register_a640(30, TERRAIN_SETTINGS, |_, _, _| {
            panic!("World3D.dll RVA 0x28e0: Too many Settings")
        });

        let preset = match render_quality {
            0 => Some(3),
            1 => Some(2),
            2 => Some(1),
            _ => None,
        };
        if let Some(preset) = preset {
            table.preset_a600(preset, |_, object, n| match object {
                WORLD3D_SETTINGS => self.option_preset_b130(n),
                TERRAIN_SETTINGS => settings::apply_preset(&mut self.terrain_settings, n, object),
                _ => panic!("World3D.dll RVA 0xa600: unknown settings interface {object:#010x}"),
            });
        }

        for (key, value) in [
            (0x001a001e, u32::from(reflections)),
            (0x006d000a, u32::from(emboss_bump != 0)),
            (0x0019001e, u32::from(emboss_bump != 0)),
            (0x001e001e, u32::from(embm != 0)),
        ] {
            table.set_a3b0(key, value, |object, index, value| match object {
                WORLD3D_SETTINGS => self.set_option_a820(index, value),
                TERRAIN_SETTINGS => settings::set_value(&mut self.terrain_settings, index, value),
                _ => panic!("World3D.dll RVA 0xa3b0: unknown settings interface {object:#010x}"),
            });
        }
    }

    // World3D.dll RVA 0xb130, option object slot +0x20. If the texture
    // library is open, the signed JLE at 0xb191 skips the loop for count <= 0.
    pub(super) fn option_preset_b130(&mut self, n: u32) -> u32 {
        (self.quality_10795110, self.quality_100a5830) = match n {
            1 => (0, 0),
            2 => (0x20000000, 2),
            _ => (0x40000000, 4),
        };
        let eax = if self.textures != 0 {
            let count = self.texture_count;
            assert!(
                count as i32 <= 0,
                "World3D.dll RVA 0xb188: re-create cached textures"
            );
            count
        } else {
            n
        };
        self.option_100234e8 = 1;
        self.option_101334ac = 1;
        eax
    }

    // World3D.dll RVA 0xa820, option object slot +8, the branch 0xaa04.
    pub(super) fn set_option_a820(&mut self, index: u32, value: u32) -> u32 {
        assert_eq!(
            index as u16, 0x6d,
            "World3D.dll RVA 0xa820: unsupported option index"
        );
        self.option_100234e8 = u32::from(value != 0);
        self.option_101334ac = value;
        value
    }

    pub(crate) fn report_terrain_options(&self, render_quality: i32) {
        eprintln!("ngi32_coverage terrain_options quality={render_quality} skip={} mask={:08x} reflections={} emboss={} embm={}", self.quality_100a5830, self.quality_10795110, self.terrain_settings.values[26], self.terrain_settings.values[25], self.terrain_settings.values[30]);
    }
}
