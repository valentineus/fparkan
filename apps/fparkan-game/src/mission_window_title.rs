//! Chooses the window title after each presented frame.

use fparkan_runtime::MissionScriptOutcome;

#[derive(Default)]
pub(super) struct MissionWindowTitle {
    completed: bool,
    fps: Option<u32>,
}

impl MissionWindowTitle {
    pub(super) fn update(
        &mut self,
        outcome: MissionScriptOutcome,
        fps: Option<u32>,
    ) -> Option<String> {
        let completed = outcome == MissionScriptOutcome::Completed;
        let changed = self.completed != completed;
        self.completed = completed;
        if let Some(fps) = fps {
            self.fps = Some(fps);
        }
        if changed && completed {
            // The original victory title is documented in docs/tomes/06-behavior.md.
            return Some("Миссия выполнена".to_owned());
        }
        if !completed && (changed || fps.is_some()) {
            return Some(self.fps.map_or_else(
                || "FParkan".to_owned(),
                |fps| format!("FParkan — {fps} FPS"),
            ));
        }
        // The exact original failure title is not established.
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{MissionScriptOutcome::*, MissionWindowTitle};

    #[test]
    fn victory_replaces_fps_immediately_and_survives_rate_updates() {
        let mut title = MissionWindowTitle::default();
        assert_eq!(
            title.update(Active, Some(60)).as_deref(),
            Some("FParkan — 60 FPS")
        );
        assert_eq!(
            title.update(Completed, None).as_deref(),
            Some("Миссия выполнена")
        );
        assert_eq!(title.update(Completed, Some(30)), None);
        assert_eq!(title.update(Completed, None), None);
        assert_eq!(
            title.update(Active, None).as_deref(),
            Some("FParkan — 30 FPS")
        );
    }

    #[test]
    fn failure_keeps_the_existing_title_without_an_unverified_caption() {
        let mut title = MissionWindowTitle::default();
        assert_eq!(title.update(Failed, None), None);
        assert_eq!(
            title.update(Failed, Some(45)).as_deref(),
            Some("FParkan — 45 FPS")
        );
        assert_eq!(
            title.update(Completed, None).as_deref(),
            Some("Миссия выполнена")
        );
        assert_eq!(
            title.update(Failed, None).as_deref(),
            Some("FParkan — 45 FPS")
        );
    }

    #[test]
    fn returning_from_victory_before_the_first_rate_sample_restores_default() {
        let mut title = MissionWindowTitle::default();
        assert!(title.update(Completed, None).is_some());
        assert_eq!(title.update(Active, None).as_deref(), Some("FParkan"));
    }
}
