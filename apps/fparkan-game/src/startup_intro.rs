//! Startup movie sequence shown before the mission menu.

use fparkan_assets::startup_movies::movie_paths;
use fparkan_platform_winit::{intro_video::IntroVideo, startup_window};
use fparkan_vfs::DirectoryVfs;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};
use winit::window::Window;

pub(super) struct StartupIntro {
    waiting: VecDeque<PathBuf>,
    playing: Option<IntroVideo>,
}

impl StartupIntro {
    pub(super) fn open(root: &Path) -> Option<Self> {
        let paths = match movie_paths(&DirectoryVfs::new(root)) {
            Ok(paths) => paths,
            Err(error) => {
                eprintln!("startup movies: {error}");
                return None;
            }
        };
        if paths.is_empty() {
            return None;
        }
        Some(Self {
            waiting: paths.iter().map(|path| root.join(path.as_str())).collect(),
            playing: None,
        })
    }

    /// Returns whether a movie is still playing.
    pub(super) fn update(&mut self, window: &Window) -> bool {
        if let Some(movie) = &self.playing {
            match movie.finished() {
                Ok(false) => return true,
                Ok(true) => {}
                Err(error) => eprintln!("startup playback: {error}"),
            }
        }
        self.playing = None;
        while let Some(path) = self.waiting.pop_front() {
            if let Err(error) = startup_window::paint(window, [1, 1], &[0]) {
                eprintln!("startup movie background: {error}");
            }
            match IntroVideo::play(window, &path) {
                Ok(movie) => {
                    self.playing = Some(movie);
                    return true;
                }
                Err(error) => eprintln!("startup movie {}: {error}", path.display()),
            }
        }
        false
    }

    pub(super) fn resize(&self, window: &Window) {
        if let Some(movie) = &self.playing {
            if let Err(error) = movie.resize(window) {
                eprintln!("startup movie resize: {error}");
            }
        }
    }
}
