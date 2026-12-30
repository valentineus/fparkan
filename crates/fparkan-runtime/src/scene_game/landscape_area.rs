//! Embedded System +0x700 landscape area. Its binding is borrowed state.

const LANDSCAPE_AREA_VTABLE_RVA: u32 = 0x000e_65b0;

/// The header is an iron3d RVA, and the other words hold interface values.
/// The pointed-to objects remain owned by their respective hosts.
#[allow(
    dead_code,
    reason = "Binding fields are retained for the +0x81ae0 call"
)]
pub(super) struct LandscapeArea {
    vtable_rva: u32,
    landscape: u32,
    provider: u32,
    provider_result: u32,
}

impl LandscapeArea {
    /// iron3d.dll +0x81a90 writes +4, +8, +0xc and finally the header.
    pub(super) fn construct_81a90() -> Self {
        Self {
            landscape: 0,
            provider: 0,
            provider_result: u32::MAX,
            vtable_rva: LANDSCAPE_AREA_VTABLE_RVA,
        }
    }

    /// iron3d.dll +0x81ad0 restores the header without clearing the fields.
    fn destroy_81ad0(&mut self) {
        self.vtable_rva = LANDSCAPE_AREA_VTABLE_RVA;
    }
}

impl Drop for LandscapeArea {
    fn drop(&mut self) {
        self.destroy_81ad0();
        #[cfg(test)]
        DROPS.with(|drops| {
            if let Some(records) = drops.borrow_mut().as_mut() {
                records.push([
                    self.vtable_rva,
                    self.landscape,
                    self.provider,
                    self.provider_result,
                ]);
            }
        });
    }
}

#[cfg(test)]
thread_local! {
    static DROPS: std::cell::RefCell<Option<Vec<[u32; 4]>>> = const {
        std::cell::RefCell::new(None)
    };
}

#[cfg(test)]
mod tests {
    use super::{super::SceneGame, DROPS, LANDSCAPE_AREA_VTABLE_RVA};

    #[test]
    fn system_area_lives_with_game_and_destruction_only_restores_header() {
        DROPS.with(|drops| *drops.borrow_mut() = Some(Vec::new()));
        let mut game = SceneGame::new();
        let area = &mut game.system_mut().landscape_area;
        assert_eq!(
            [
                area.vtable_rva,
                area.landscape,
                area.provider,
                area.provider_result
            ],
            [LANDSCAPE_AREA_VTABLE_RVA, 0, 0, u32::MAX]
        );
        area.vtable_rva = 0;
        area.landscape = 0x1234;
        area.provider = 0x5678;
        area.provider_result = 0x9abc;
        // Moving the game between pending and loaded ownership keeps the area.
        let mut pending = Some(Box::new(game));
        let loaded = pending.take().unwrap();
        assert_eq!(loaded.system().landscape_area.landscape, 0x1234);
        assert!(pending.is_none());
        drop(loaded);
        DROPS.with(|drops| {
            assert_eq!(
                drops.borrow_mut().take().unwrap(),
                [[LANDSCAPE_AREA_VTABLE_RVA, 0x1234, 0x5678, 0x9abc]]
            );
        });
        let fresh = SceneGame::new();
        let area = &fresh.system().landscape_area;
        assert_eq!(
            [
                area.vtable_rva,
                area.landscape,
                area.provider,
                area.provider_result
            ],
            [LANDSCAPE_AREA_VTABLE_RVA, 0, 0, u32::MAX]
        );
    }
}
