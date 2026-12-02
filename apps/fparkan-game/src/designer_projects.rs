//! The original designer's named Unit DAT files under the game root.

use fparkan_runtime::{
    is_saved_factory_project_name, restore_factory_design, Engine, FactoryPartChange,
    StartingCockpit,
};
use std::{fs, io, io::Write, path::Path};

pub(super) const NAME_LIMIT: usize = 16;

pub(super) struct SavedProject {
    pub(super) name: String,
    pub(super) choice: Option<usize>,
    pub(super) scheme: usize,
    pub(super) changes: Vec<FactoryPartChange>,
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
        if let Some((scheme, changes)) = restore_factory_design(engine, cockpit, schemes, &bytes) {
            let choice = choices
                .iter()
                .find_map(|&(choice, index)| (index == scheme).then_some(choice));
            projects.push(SavedProject {
                name: name.to_owned(),
                choice,
                scheme,
                changes,
            });
        }
    }
    projects.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    Ok(projects)
}
