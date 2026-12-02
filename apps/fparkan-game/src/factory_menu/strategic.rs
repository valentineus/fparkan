use super::{
    check_factory_design, decode_unit_dat, factory_design_bytes, register_saved_factory_project,
    Arc, FactoryChoice, FactoryMenu, ObjectHandle, PreparedProjectModel, StaticVulkanApp,
};
use fparkan_runtime::{clan_factory_schemes, remember_strategic_factory_project};

impl StaticVulkanApp {
    pub(in crate::factory_menu) fn send_strategic_project(&mut self, plant: ObjectHandle) {
        let result = self.transfer_strategic_project(plant);
        match result {
            Ok(Some(scheme)) => {
                self.factory_menu = None;
                self.select_transferred_factory_project(plant, scheme);
            }
            Ok(None) => {}
            Err(error) => {
                eprintln!("strategic_designer_transfer_rejected {error}");
                self.present_computer_notice(0x83f, self.simulation_time_ms);
            }
        }
    }

    fn transfer_strategic_project(&mut self, plant: ObjectHandle) -> Result<Option<usize>, String> {
        let (Some(menu), Some(engine), Some(cockpit), Some(panel)) = (
            &self.factory_menu,
            &mut self.mission_engine,
            self.cockpit,
            &self.overlay.factory_projects,
        ) else {
            return Ok(None);
        };
        let Some(designer) = &menu.designer else {
            return Ok(None);
        };
        let root = panel.asset_root.clone();
        let active = designer.active_scheme(&menu.choices);
        let (scheme, model) = if designer.preview_project.is_none() && designer.changes.is_empty() {
            let Some(scheme) = active else {
                return Ok(None);
            };
            check_factory_design(engine, cockpit, scheme, &[])
                .map_err(|error| error.to_string())?;
            (scheme, None)
        } else {
            // Use the same snapshot for the preview and the factory's prepared world objects.
            let model = if let Some(project) = designer
                .preview_project
                .as_ref()
                .filter(|_| designer.changes.is_empty())
            {
                project.clone()
            } else {
                let bytes: Arc<[u8]> = if let Some(project) = &designer.preview_project {
                    project.bytes_with_parts(&designer.changes)
                } else {
                    let Some(scheme) = active else {
                        return Ok(None);
                    };
                    factory_design_bytes(engine, scheme, &designer.changes).map(Into::into)
                }
                .map_err(|error| error.to_string())?;
                let project = decode_unit_dat(&bytes).map_err(|error| error.to_string())?;
                Arc::new(PreparedProjectModel::prepare(engine, project, bytes)?)
            };
            let scheme =
                register_saved_factory_project(engine, cockpit, Some(plant), model.bytes.clone())
                    .map_err(|error| error.to_string())?;
            (scheme, Some(model))
        };
        self.append_factory_scene(&root)?;
        let engine = self.mission_engine.as_mut().expect("factory mission");
        remember_strategic_factory_project(engine, cockpit, plant, scheme)
            .map_err(|error| error.to_string())?;
        if let Some((model, panel)) = model.zip(
            self.overlay
                .factory_projects
                .as_mut()
                .and_then(|panel| panel.designer.as_mut()),
        ) {
            panel.remember_live_model(scheme, model);
        }
        Ok(Some(scheme))
    }

    pub(crate) fn open_strategic_designer(&mut self, plant: ObjectHandle, cursor: [f32; 2]) {
        let Some((engine, cockpit)) = self.mission_engine.as_ref().zip(self.cockpit) else {
            return;
        };
        let Ok(choices) = clan_factory_schemes(engine, cockpit) else {
            return;
        };
        let choices = choices
            .into_iter()
            .filter(|(factory, _, _)| *factory == plant)
            .map(|(_, scheme, path)| FactoryChoice {
                factory: Some(plant),
                scheme,
                name: path.rsplit('/').next().unwrap_or(path).to_owned(),
                changes: Vec::new(),
            })
            .collect();
        let mut menu = FactoryMenu::new(choices);
        menu.strategy_plant = Some(plant);
        menu.cursor = cursor;
        menu.open_designer(Some(engine), Some(cockpit));
        self.factory_menu = Some(menu);
        self.pressed_keys.clear();
        self.player_build_pressed = false;
        self.update_mission_title();
    }
}
