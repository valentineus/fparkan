//! The original designer's named Unit DAT files under the game root.

use fparkan_assets::designer_screen::{designer_sockets, DesignerSocket};
use fparkan_assets::MissionAssets;
use fparkan_prototype::UnitDat;
use fparkan_runtime::{
    edit_factory_project, inspect_saved_factory_project, is_saved_factory_project_name,
    prepare_saved_factory_preview, restore_factory_design, Engine, EngineError, FactoryPartChange,
    StartingCockpit,
};
use fparkan_world::ObjectHandle;
use std::{fs, io, io::Write, path::Path, sync::Arc};

pub(super) const NAME_LIMIT: usize = 16;

pub(super) struct SavedProject {
    pub(super) name: String,
    pub(super) layout: SavedLayout,
}

pub(super) enum SavedLayout {
    Factory {
        choice: Option<usize>,
        scheme: usize,
        changes: Vec<FactoryPartChange>,
    },
    Preview {
        project: UnitDat,
        bytes: Arc<[u8]>,
    },
}

pub(super) struct PreparedProjectModel {
    pub(super) project: UnitDat,
    pub(super) bytes: Arc<[u8]>,
    pub(super) geometry: super::designer_geometry::DesignerGeometry,
    pub(super) sockets: Vec<DesignerSocket>,
}

impl PreparedProjectModel {
    pub(super) fn prepare(
        engine: &Engine,
        project: UnitDat,
        bytes: Arc<[u8]>,
    ) -> Result<Self, String> {
        let assets = prepare_saved_factory_preview(engine, &project, bytes.clone())
            .map_err(|error| error.to_string())?;
        Self::from_assets(project, bytes, &assets)
    }

    pub(super) fn from_assets(
        project: UnitDat,
        bytes: Arc<[u8]>,
        assets: &MissionAssets,
    ) -> Result<Self, String> {
        let geometry = super::designer_geometry::DesignerGeometry::prepare(&project, assets)?;
        let sockets = designer_sockets(assets, 0, &project.records);
        Ok(Self {
            project,
            bytes,
            geometry,
            sockets,
        })
    }

    pub(super) fn bytes_with_parts(
        &self,
        changes: &[FactoryPartChange],
    ) -> Result<Arc<[u8]>, EngineError> {
        if changes.is_empty() {
            Ok(self.bytes.clone())
        } else {
            edit_factory_project(&self.project, changes)
        }
    }
}

pub(super) enum ProjectDialog {
    Save {
        name: String,
    },
    Load {
        projects: Vec<SavedProject>,
        first: usize,
    },
}

pub(super) fn name_character(value: char) -> bool {
    value.is_alphanumeric() || matches!(value, '_' | '-' | ' ')
}

pub(super) fn save_project(directory: &Path, name: &str, bytes: &[u8]) -> io::Result<String> {
    let name = name.trim();
    let folded = name.to_ascii_lowercase();
    let device = matches!(folded.as_str(), "con" | "aux" | "nul" | "prn")
        || (folded.len() == 4
            && (folded.starts_with("com") || folded.starts_with("lpt"))
            && folded.as_bytes()[3].is_ascii_digit());
    let filename = format!("{name}.dat");
    if name.is_empty()
        || name.chars().count() > NAME_LIMIT
        || !name.chars().all(name_character)
        || device
        || !is_saved_factory_project_name(&filename)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid Unit DAT name",
        ));
    }
    let path = directory.join(&filename);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(filename)
}

pub(super) fn browse_projects(
    directory: &Path,
    engine: &Engine,
    cockpit: StartingCockpit,
    plant: Option<ObjectHandle>,
    choices: &[(usize, usize)],
    prepared: &[usize],
) -> io::Result<Vec<SavedProject>> {
    let mut projects = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !is_saved_factory_project_name(name) || !entry.file_type()?.is_file() {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("designer_project_unreadable file={name:?} {error}");
                continue;
            }
        };
        let schemes = choices
            .iter()
            .map(|&(_, scheme)| scheme)
            .chain(prepared.iter().copied());
        let layout = if let Some((scheme, changes)) =
            restore_factory_design(engine, cockpit, schemes, &bytes)
        {
            let choice = choices
                .iter()
                .find_map(|&(choice, index)| (index == scheme).then_some(choice));
            SavedLayout::Factory {
                choice,
                scheme,
                changes,
            }
        } else if let Some(project) = inspect_saved_factory_project(engine, cockpit, plant, &bytes)
        {
            SavedLayout::Preview {
                project,
                bytes: bytes.into(),
            }
        } else {
            continue;
        };
        projects.push(SavedProject {
            name: name.to_owned(),
            layout,
        });
    }
    projects.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    Ok(projects)
}
