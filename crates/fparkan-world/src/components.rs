use fparkan_binary::crt::{
    control87::control87,
    text::{fgets, sscanf_d_s_s},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Components {
    pub rows_666b8: [[u32; 4]; 50],
    pub count_795284: u32,
    pub last_795288: u32,
}

impl Default for Components {
    fn default() -> Self {
        Self {
            rows_666b8: [[0; 4]; 50],
            count_795284: 0,
            last_795288: 0,
        }
    }
}

impl Components {
    // World3D.dll RVA 0x14790. Чтение списка и загрузка адресов компонентов.
    pub fn load_components_addr_14790(
        &mut self,
        name: &[u8],
        frame: &mut [u8; 0x180],
        diagnostic: &mut [u8; 128],
        cw: &mut u16,
        open: impl FnOnce(&mut Self, &[u8], &[u8]) -> Option<(Vec<u8>, u32)>,
        mut load: impl FnMut(&mut Self, &[u8], &mut u16) -> u32,
        mut proc: impl FnMut(&mut Self, u32, &[u8], &mut u16) -> u32,
        close: impl FnOnce(&mut Self) -> u32,
        error: impl FnOnce(&mut Self, u32, &[u8], u32) -> u32,
    ) -> u32 {
        let Some((input, mut flags)) = open(self, name, b"rt") else {
            return error(self, 0x26bf8, b"Component Address File not found.\n", 0);
        };
        self.count_795284 = 0;
        let mut remaining = input.as_slice();
        let (symbol, rest) = frame.split_at_mut(0x40);
        let (dll, line) = rest.split_at_mut(0x40);
        while flags & 0x10 == 0 {
            fgets(line, 200, &mut remaining, &mut flags);
            let len = line
                .iter()
                .position(|&byte| byte == 0)
                .expect("World3D.dll RVA 0x1480a: чтение за границей строки");
            if len < 5 || line.starts_with(b"//") {
                continue;
            }
            let row = self
                .rows_666b8
                .get_mut(self.count_795284 as usize)
                .expect("World3D.dll RVA 0x14857: идентификатор за границей таблицы");
            sscanf_d_s_s(&line[..len], &mut row[0], dll, symbol);

            let saved = control87(cw, 0, 0);
            let dll_end = dll
                .iter()
                .position(|&byte| byte == 0)
                .expect("World3D.dll RVA 0x1486f: чтение за границей имени DLL");
            let module = load(self, &dll[..dll_end], cw);
            self.rows_666b8
                .get_mut(self.count_795284 as usize)
                .expect("World3D.dll RVA 0x1487d: HMODULE за границей таблицы")[1] = module;
            control87(cw, saved, u32::MAX);

            let module = self
                .rows_666b8
                .get(self.count_795284 as usize)
                .expect("World3D.dll RVA 0x14894: HMODULE за границей таблицы")[1];
            if module == 0 {
                return error(self, 0x26bc8, b"LoadComponentAddr: DLL not found.\n", 0);
            }
            let symbol_end = symbol
                .iter()
                .position(|&byte| byte == 0)
                .expect("World3D.dll RVA 0x148a4: чтение за границей имени экспорта");
            let symbol = &symbol[..symbol_end];
            let address = proc(self, module, symbol, cw);
            self.rows_666b8
                .get_mut(self.count_795284 as usize)
                .expect("World3D.dll RVA 0x148b5: FARPROC за границей таблицы")[3] = address;
            if address == 0 {
                let mut len = 0;
                for &byte in b"LoadComponentAddr: Function <"
                    .iter()
                    .chain(symbol)
                    .chain(b"> in DLL not found.\n\0")
                {
                    *diagnostic.get_mut(len).expect(
                        "World3D.dll RVA 0x1490e: запись за границей диагностического буфера",
                    ) = byte;
                    len += 1;
                }
                return error(self, 0x13d520, &diagnostic[..len - 1], 0);
            }
            self.count_795284 = self.count_795284.wrapping_add(1);
        }
        close(self)
    }

    // World3D.dll RVA 0x14980. Создание компонента по первому совпавшему ID.
    pub fn load_component_14980(
        &mut self,
        id: u32,
        args: [u32; 4],
        invoke: impl FnOnce(&mut Self, u32, [u32; 4]) -> u32,
        error: impl FnOnce(&mut Self, u32, &[u8], u32) -> u32,
    ) -> u32 {
        let n = self.count_795284;
        let mut i = 0u32;
        while (i as i32) < (n as i32) {
            let row = self
                .rows_666b8
                .get(i as usize)
                .expect("World3D.dll RVA 0x14996: идентификатор за границей таблицы");
            if row[0] == id {
                break;
            }
            i = i.wrapping_add(1);
        }
        if i == n {
            error(self, 0x23afc, b"LoadComponent: Component ID not found.", 0);
            return 0;
        }
        let address = self
            .rows_666b8
            .get(i as usize)
            .expect("World3D.dll RVA 0x149d2: FARPROC за границей таблицы")[3];
        let result = invoke(self, address, args);
        self.last_795288 = result;
        result
    }

    // World3D.dll RVA 0x14930. Освобождение модулей из таблицы компонентов.
    pub fn free_components_addr_14930(
        &mut self,
        mut free: impl FnMut(&mut Self, u32) -> u32,
    ) -> u32 {
        let mut eax = self.count_795284;
        let mut i = 0u32;
        while (i as i32) < (eax as i32) {
            let module = self
                .rows_666b8
                .get(i as usize)
                .expect("World3D.dll RVA 0x14949: HMODULE за границей таблицы")[1];
            if module != 0 {
                free(self, module);
            }
            eax = self.count_795284;
            self.rows_666b8
                .get_mut(i as usize)
                .expect("World3D.dll RVA 0x14957: HMODULE за границей таблицы")[1] = 0;
            i = i.wrapping_add(1);
        }
        self.count_795284 = 0;
        eax
    }

    // World3D.dll RVA 0x14390 @0x14503..0x14556. Встроенный цикл stdCloseGame.
    pub fn std_close_game_14503(
        &mut self,
        word_795238: &mut u32,
        window_795168: &mut u32,
        material_refs: &mut u32,
        mut free: impl FnMut(&mut Self, u32) -> u32,
    ) -> u32 {
        let mut eax = self.count_795284;
        let mut i = 0u32;
        *word_795238 = 0;
        while (i as i32) < (eax as i32) {
            let h = self
                .rows_666b8
                .get(i as usize)
                .expect("World3D.dll RVA 0x1451f: HMODULE за границей таблицы")[1];
            if h != 0 {
                free(self, h);
            }
            eax = self.count_795284;
            self.rows_666b8
                .get_mut(i as usize)
                .expect("World3D.dll RVA 0x1452d: HMODULE за границей таблицы")[1] = 0;
            i = i.wrapping_add(1);
        }
        eax = *material_refs;
        self.count_795284 = 0;
        *window_795168 = 0;
        if eax != 0 {
            *material_refs = 0;
        }
        eax
    }
}

#[cfg(test)]
mod tests;
