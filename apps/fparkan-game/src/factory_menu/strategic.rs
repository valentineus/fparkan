use super::{
    check_factory_design, factory_design_bytes, Arc, FactoryChoice, FactoryMenu, ObjectHandle,
    PreparedProjectModel, StartingCockpit, StaticVulkanApp,
};
use crate::live_factory_scene::FactorySceneExtension;
use fparkan_runtime::{
    begin_saved_factory_project, clan_factory_schemes, remember_strategic_factory_project,
    EngineError, PreparedSavedFactoryProject, SavedFactoryProject,
};
use std::sync::mpsc::{self, Receiver, TryRecvError};

struct PreparedTransfer {
    project: PreparedSavedFactoryProject,
    preview: Arc<PreparedProjectModel>,
    scene: FactorySceneExtension,
}

pub(super) struct StrategicTransfer {
    plant: ObjectHandle,
    cockpit: StartingCockpit,
    prepared: Receiver<Result<PreparedTransfer, String>>,
}

impl StaticVulkanApp {
    pub(in crate::factory_menu) fn send_strategic_project(&mut self, plant: ObjectHandle) {
        if let Err(error) = self.begin_strategic_project(plant) {
            self.reject_strategic_project(error);
        }
    }

    fn begin_strategic_project(&mut self, plant: ObjectHandle) -> Result<(), String> {
        let (Some(menu), Some(engine), Some(cockpit)) =
            (&self.factory_menu, &self.mission_engine, self.cockpit)
        else {
            return Ok(());
        };
        let Some(designer) = menu
            .designer
            .as_ref()
            .filter(|view| view.transfer.is_none())
        else {
            return Ok(());
        };
        let active = designer.active_scheme(&menu.choices);
        let bytes = if let Some(project) = &designer.preview_project {
            project.bytes_with_parts(&designer.changes)
        } else if let Some(scheme) = active {
            if designer.changes.is_empty() {
                check_factory_design(engine, cockpit, scheme, &[])
                    .map_err(|error| error.to_string())?;
                return self.finish_strategic_project(cockpit, plant, scheme, None);
            }
            factory_design_bytes(engine, scheme, &designer.changes).map(Into::into)
        } else {
            return Ok(());
        }
        .map_err(|error| error.to_string())?;
        let job = match begin_saved_factory_project(engine, cockpit, Some(plant), bytes)
            .map_err(|error| error.to_string())?
        {
            SavedFactoryProject::Existing(scheme) => {
                return self.finish_strategic_project(cockpit, plant, scheme, None);
            }
            SavedFactoryProject::New(job) => job,
        };
        let preview = designer
            .preview_project
            .clone()
            .filter(|_| designer.changes.is_empty());
        let root = self
            .overlay
            .factory_projects
            .as_ref()
            .ok_or("missing factory panel")?
            .asset_root
            .clone();
        let slots = self.factory_scene_slots();
        let (send, prepared) = mpsc::channel();
        std::thread::Builder::new()
            .name("factory-project".into())
            .spawn(move || {
                let result = job
                    .prepare()
                    .map_err(|error| error.to_string())
                    .and_then(|project| {
                        let model = match preview {
                            Some(model) => model,
                            None => {
                                let (spec, bytes, assets) = project.preview();
                                Arc::new(PreparedProjectModel::from_assets(
                                    spec.clone(),
                                    bytes,
                                    assets,
                                )?)
                            }
                        };
                        let scene = FactorySceneExtension::prepare_saved(&root, slots, &project)?;
                        Ok(PreparedTransfer {
                            project,
                            preview: model,
                            scene,
                        })
                    });
                let _ = send.send(result);
            })
            .map_err(|error| error.to_string())?;
        let designer = self
            .factory_menu
            .as_mut()
            .and_then(|menu| menu.designer.as_mut())
            .expect("the designer is open");
        designer.transfer = Some(StrategicTransfer {
            plant,
            cockpit,
            prepared,
        });
        designer.file_status = Some("Подготовка проекта".into());
        designer.dirty = true;
        Ok(())
    }

    pub(crate) fn poll_strategic_project(&mut self) {
        let Some(designer) = self
            .factory_menu
            .as_mut()
            .and_then(|menu| menu.designer.as_mut())
        else {
            return;
        };
        let Some(transfer) = &designer.transfer else {
            return;
        };
        let result = match transfer.prepared.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("project worker stopped".into()),
        };
        let (cockpit, plant) = (transfer.cockpit, transfer.plant);
        designer.transfer = None;
        designer.file_status = None;
        designer.dirty = true;
        let result = result.and_then(
            |PreparedTransfer {
                 project,
                 preview,
                 scene,
             }| {
                // The render installation only touches presentation state.
                let mut engine = self
                    .mission_engine
                    .take()
                    .ok_or("factory mission is unavailable")?;
                let scheme = project.register_after(&mut engine, cockpit, Some(plant), || {
                    self.install_factory_scene(scene)
                        .map_err(EngineError::Production)
                });
                self.mission_engine = Some(engine);
                let scheme = scheme.map_err(|error| error.to_string())?;
                self.finish_strategic_project(cockpit, plant, scheme, Some(preview))
            },
        );
        if let Err(error) = result {
            self.reject_strategic_project(error);
        }
    }

    fn finish_strategic_project(
        &mut self,
        cockpit: StartingCockpit,
        plant: ObjectHandle,
        scheme: usize,
        model: Option<Arc<PreparedProjectModel>>,
    ) -> Result<(), String> {
        let root = self
            .overlay
            .factory_projects
            .as_ref()
            .ok_or("missing factory panel")?
            .asset_root
            .clone();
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
        self.factory_menu = None;
        self.select_transferred_factory_project(plant, scheme);
        Ok(())
    }

    fn reject_strategic_project(&mut self, error: String) {
        eprintln!("strategic_designer_transfer_rejected {error}");
        self.present_computer_notice(0x83f, self.simulation_time_ms);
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
