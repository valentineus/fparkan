use std::sync::Arc;

use fparkan_terrain::shader::lifetime::{create_shader_2d130, dll_main_e820, query_2d390};

use crate::ffi::{dx7::Dx7, ngi_com::Ngi};

// Профиль GOG: фактические ответы LoadLibraryA, RVA экспортов из PE DLL.
pub(super) const TERRAIN: u32 = 0x026e_0000;
const ANIMESH: u32 = 0x02f6_0000;
const MISLOAD: u32 = 0x00df_0000;
// ESP на входе Terrain 0x2a6f0 от 0x27d7f, перед определением FS:[0] на стеке.
pub(in crate::ffi) const SETTINGS_ESP: u32 = 0x001a_f74c;

impl Ngi {
    // Terrain.dll RVA 0xe820. Присоединение DLL в профиле запуска.
    pub(in crate::ffi) fn attach_terrain_e820(&mut self, dx7: &mut Dx7) {
        assert_eq!(
            dll_main_e820(
                &mut self.heap,
                dx7,
                &mut self.terrain_buffers.shader,
                TERRAIN,
                1,
                0
            ),
            1
        );
    }

    // Terrain.dll RVA 0xe820. Отсоединение DLL после завершения игры.
    pub(in crate::ffi) fn detach_terrain_e820(&mut self, dx7: &mut Dx7) {
        let shader = &mut self.terrain_buffers.shader;
        let object = shader.object_72068;
        let before = shader.created_7206c;
        let module = shader.module_719f0;
        assert_eq!(dll_main_e820(&mut self.heap, dx7, shader, module, 0, 0), 1);
        let after = shader.created_7206c;
        let saved = shader.object_72068;
        eprintln!("ngi32_coverage terrain_shader_detach object={object:08x} before={before} after={after} saved={saved:08x}");
    }

    // World3D.dll RVA 0x13f9c. Загрузка таблицы адресов компонентов в stdInitGame.
    pub(in crate::ffi) fn load_components_13f9c(
        &mut self,
        settings: [u32; 36],
        read: impl FnOnce(&[u8]) -> Option<Arc<[u8]>>,
    ) -> Result<(), String> {
        self.terrain_buffers.settings_72c34 = settings;
        let mut diagnostic = None;
        self.components.load_components_addr_14790(
            b"Comp.ini",
            &mut [0; 0x180],
            &mut [0; 128],
            &mut self.control_word,
            |_, name, mode| {
                assert_eq!(
                    mode, b"rt",
                    "World3D.dll RVA 0x147a4: неожиданный режим fopen"
                );
                let bytes = read(name)?;
                let mut logical = Vec::with_capacity(bytes.len());
                let mut bytes = bytes.iter().copied().peekable();
                while let Some(byte) = bytes.next() {
                    if byte == 0x1a {
                        break;
                    }
                    if byte == b'\r' && bytes.peek() == Some(&b'\n') {
                        bytes.next();
                        logical.push(b'\n');
                    } else {
                        logical.push(byte);
                    }
                }
                Some((logical, 0x101))
            },
            |_, name, _| {
                let (module, index) = if name.eq_ignore_ascii_case(b"terrain.dll") {
                    (TERRAIN, 0)
                } else if name.eq_ignore_ascii_case(b"animesh.dll") {
                    (ANIMESH, 1)
                } else if name.eq_ignore_ascii_case(b"misload.dll") {
                    (MISLOAD, 2)
                } else {
                    return 0;
                };
                self.component_refs[index] = self.component_refs[index]
                    .checked_add(1)
                    .expect("World3D.dll RVA 0x1486f: переполнение числа ссылок на модуль");
                module
            },
            |_, module, name, _| {
                let rva = match (module, name) {
                    (TERRAIN, b"CreateAtmosphere") => 0x3e780,
                    (TERRAIN, b"CreateLightManager") => 0x4bd40,
                    (TERRAIN, b"CreatePrimitives") => 0x3a950,
                    (TERRAIN, b"CreatePrimitives2") => 0x3ad30,
                    (TERRAIN, b"CreateShader") => 0x2d130,
                    (TERRAIN, b"GetShade") => 0x27720,
                    (TERRAIN, b"GetWorld") => 0x166a0,
                    (TERRAIN, b"InitializeSettings") => 0x383e0,
                    (TERRAIN, b"LoadBuilding") => 0x32490,
                    (TERRAIN, b"LoadCamera") => 0x4ebe0,
                    (TERRAIN, b"LoadLandscape") => 0xe860,
                    (TERRAIN, b"stdGetCurrentCamera2") => 0x4fd80,
                    (TERRAIN, b"stdSetCurrentCamera2") => 0x4fd40,
                    (ANIMESH, b"LoadAgent") => 0x16a00,
                    (ANIMESH, b"LoadAniMesh") => 0x16a70,
                    (MISLOAD, b"CreateMissionData") => 0x1000,
                    (MISLOAD, b"LoadResearch") => 0x25f0,
                    _ => return 0,
                };
                module.wrapping_add(rva)
            },
            |_| 0,
            |_, rva, message, _| {
                diagnostic = Some(format!(
                    "World3D.dll RVA 0x14790 -> 0x28e0 ({rva:#x}): {}",
                    String::from_utf8_lossy(message)
                ));
                0
            },
        );
        if let Some(diagnostic) = diagnostic {
            return Err(diagnostic);
        }
        let count = self.components.count_795284;
        let cw = self.control_word;
        let rows = &self.components.rows_666b8[..count as usize];
        eprintln!("ngi32_coverage world3d_components count={count} cw={cw:04x} rows={rows:08x?} settings={settings:08x?}");
        Ok(())
    }

    // World3D.dll RVA 0x14390, @0x14503..0x14556. Освобождение компонентов в stdCloseGame.
    pub(in crate::ffi) fn close_components_14503(&mut self, material_refs: &mut u32) -> u32 {
        let eax = self.components.std_close_game_14503(
            &mut self.word_795238,
            &mut self.window_795168,
            material_refs,
            |_, module| {
                let index = match module {
                    TERRAIN => 0,
                    ANIMESH => 1,
                    MISLOAD => 2,
                    _ => panic!("World3D.dll RVA 0x14526: неизвестный HMODULE {module:#010x}"),
                };
                self.component_refs[index] = self.component_refs[index].checked_sub(1)
                    .unwrap_or_else(|| panic!("World3D.dll RVA 0x14526: нет приобретённой ссылки на модуль {module:#010x}"));
                eprintln!("ngi32_coverage world3d_free_component module={module:08x}");
                1
            },
        );
        let count = self.components.count_795284;
        let refs = self.component_refs;
        let last = self.components.last_795288;
        let interface = self.world_shader_795174;
        eprintln!("ngi32_coverage world3d_components_closed count={count} refs={refs:?} last={last:08x} interface={interface:08x}");
        eax
    }

    // World3D.dll RVA 0x14980. Импорт Terrain @0x5488a для создания шейдера.
    pub(in crate::ffi) fn load_shader_14980(
        &mut self,
        dx7: &mut Dx7,
        temp2: &mut Option<u32>,
    ) -> u32 {
        let previous = self.components.last_795288;
        let object = self.components.load_component_14980(
            6,
            [0; 4],
            |_, address, args| {
                assert_eq!(
                    address,
                    TERRAIN + 0x2d130,
                    "World3D.dll RVA 0x149d2: неподдерживаемый адрес {address:#010x}"
                );
                create_shader_2d130(
                    &mut self.heap,
                    dx7,
                    &mut self.terrain_buffers.shader,
                    args,
                    temp2,
                )
            },
            |_, _, message, _| {
                eprintln!(
                    "World3D.dll RVA 0x149ae: {}",
                    String::from_utf8_lossy(message)
                );
                0
            },
        );
        let last = self.components.last_795288;
        let created = self.terrain_buffers.shader.created_7206c;
        eprintln!("ngi32_coverage world3d_load_shader previous={previous:08x} object={object:08x} last={last:08x} created={created}");
        object
    }

    // World3D.dll RVA 0x13e90, @0x140df..0x14148. Прямой поиск шейдера и QueryInterface.
    pub(in crate::ffi) fn world_shader_1411c(&mut self, dx7: &mut Dx7) -> Result<(), String> {
        let n = self.components.count_795284;
        let mut i = 0u32;
        while (i as i32) < (n as i32) {
            let row = self
                .components
                .rows_666b8
                .get(i as usize)
                .ok_or("World3D.dll RVA 0x140f3: индекс компонента за границей таблицы")?;
            if row[0] == 6 {
                break;
            }
            i = i.wrapping_add(1);
        }
        if i == n {
            return Err("World3D.dll RVA 0x1410a: LoadComponent: Component ID not found. World3D.dll RVA 0x14129: null shader object".into());
        }
        let address = self
            .components
            .rows_666b8
            .get(i as usize)
            .ok_or("World3D.dll RVA 0x1411c: адрес компонента за границей таблицы")?[3];
        if address != TERRAIN + 0x2d130 {
            return Err(format!(
                "World3D.dll RVA 0x1411c: неподдерживаемый адрес {address:#010x}"
            ));
        }
        let base = create_shader_2d130(
            &mut self.heap,
            dx7,
            &mut self.terrain_buffers.shader,
            [0; 4],
            &mut None,
        );
        self.components.last_795288 = base;
        if base == 0 {
            return Err("World3D.dll RVA 0x14129: null shader object".into());
        }
        let vtable = self.heap.word(base, 0x14129);
        if vtable != 0x100652a4 {
            return Err(format!(
                "World3D.dll RVA 0x14135: неподдерживаемая таблица шейдера {vtable:#010x}"
            ));
        }
        if query_2d390(base, 4, Some(&mut self.world_shader_795174)) == 0 {
            return Err("World3D.dll RVA 0x14141: unable to query shader interface".into());
        }
        let last = self.components.last_795288;
        let interface = self.world_shader_795174;
        eprintln!("ngi32_coverage world3d_shader_direct object={base:08x} last={last:08x} interface={interface:08x}");
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod building_registration_tests;
