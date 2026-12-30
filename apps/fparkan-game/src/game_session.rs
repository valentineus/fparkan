//! Ownership of a windowed launch from its request to the one-time app transfer.
//!
//! This owns the existing launch data. The System callback and scene ownership
//! are separate, unfinished parts of the original game lifecycle.

use super::VariationLaunch;
use crate::audio::GameVariationSeeds;
use std::sync::mpsc::{Receiver, TryRecvError};

const LAUNCH_UNAVAILABLE: &str = "mission launch has already been started or cancelled";

pub(super) struct GameSession<Request, Prepared, Event> {
    phase: Phase<Request, Prepared, Event>,
}

enum Phase<Request, Prepared, Event> {
    Requested(Request),
    Starting(VariationLaunch),
    Loading {
        variation: VariationLaunch,
        events: Receiver<Event>,
    },
    Ready {
        variation: VariationLaunch,
        prepared: Prepared,
    },
    Transferred,
    Cancelled,
    Failed,
}

impl<Request, Prepared, Event> GameSession<Request, Prepared, Event> {
    pub(super) fn new(request: Request) -> Self {
        Self {
            phase: Phase::Requested(request),
        }
    }

    // Menu selection can change the request until the launch clocks are read.
    pub(super) fn requested_mut(&mut self) -> Result<&mut Request, &'static str> {
        match &mut self.phase {
            Phase::Requested(request) => Ok(request),
            _ => Err(LAUNCH_UNAVAILABLE),
        }
    }

    // createGame initializes the two records before mission preparation.
    pub(super) fn begin_with(
        &mut self,
        clock: impl FnMut() -> u64,
    ) -> Result<Request, &'static str> {
        if !matches!(self.phase, Phase::Requested(_)) {
            return Err(LAUNCH_UNAVAILABLE);
        }
        let Phase::Requested(request) = std::mem::replace(&mut self.phase, Phase::Failed) else {
            unreachable!();
        };
        let mut variation = VariationLaunch::default();
        variation.start_with(clock);
        self.phase = Phase::Starting(variation);
        Ok(request)
    }

    pub(super) fn start_worker(&mut self, events: Receiver<Event>) {
        let Phase::Starting(variation) = std::mem::replace(&mut self.phase, Phase::Failed) else {
            unreachable!("worker must be started after the launch clocks");
        };
        self.phase = Phase::Loading { variation, events };
    }

    pub(super) fn try_event(&self) -> Result<Event, TryRecvError> {
        match &self.phase {
            Phase::Loading { events, .. } => events.try_recv(),
            _ => Err(TryRecvError::Empty),
        }
    }

    pub(super) fn prepared(&mut self, prepared: Prepared) {
        let Phase::Loading { variation, .. } = std::mem::replace(&mut self.phase, Phase::Failed)
        else {
            unreachable!("preparation must finish while the worker is loading");
        };
        self.phase = Phase::Ready {
            variation,
            prepared,
        };
    }

    // The caller must first establish that the window can be attached.
    pub(super) fn take_ready(&mut self) -> Option<(Prepared, GameVariationSeeds)> {
        if !matches!(self.phase, Phase::Ready { .. }) {
            return None;
        }
        let Phase::Ready {
            mut variation,
            prepared,
        } = std::mem::replace(&mut self.phase, Phase::Transferred)
        else {
            unreachable!();
        };
        Some((
            prepared,
            variation.0.take().expect("ready launch has clocks"),
        ))
    }

    pub(super) fn cancel(&mut self) {
        self.phase = Phase::Cancelled;
    }

    pub(super) fn fail(&mut self) {
        self.phase = Phase::Failed;
    }
}

#[cfg(test)]
mod tests {
    use super::{GameSession, GameVariationSeeds};
    use std::{cell::Cell, sync::mpsc};

    #[test]
    fn launch_transfers_once_after_worker_completion() {
        let clock = Cell::new(10);
        let mut session = GameSession::<_, &str, u32>::new("request");
        assert!(session.take_ready().is_none());
        let request = session
            .begin_with(|| {
                let value = clock.get();
                clock.set(value + 1);
                value
            })
            .unwrap();
        assert_eq!(request, "request");
        assert_eq!(clock.get(), 12);
        assert!(session
            .begin_with(|| panic!("second launch read a clock"))
            .is_err());
        let (send, receive) = mpsc::channel();
        session.start_worker(receive);
        send.send(2).unwrap();
        assert_eq!(session.try_event(), Ok(2));
        assert!(session.take_ready().is_none());
        session.prepared("prepared");
        let (prepared, seeds) = session.take_ready().unwrap();
        let mut expected = [10, 11].into_iter();
        assert_eq!(prepared, "prepared");
        assert_eq!(
            seeds,
            GameVariationSeeds::from_clocks(|| expected.next().unwrap())
        );
        assert!(session.take_ready().is_none());
        assert!(send.send(3).is_err());
    }

    #[test]
    fn selection_is_owned_by_the_request_until_launch() {
        let mut session = GameSession::<String, (), ()>::new(String::from("initial"));
        *session.requested_mut().unwrap() = String::from("selected mission");
        let address = session.requested_mut().unwrap().as_ptr();
        let mut reads = 0;
        let request = session
            .begin_with(|| {
                reads += 1;
                reads
            })
            .unwrap();
        assert_eq!(reads, 2);
        assert_eq!(request, "selected mission");
        assert_eq!(request.as_ptr(), address);
        assert!(session.requested_mut().is_err());
        let (_, receive) = mpsc::channel();
        session.start_worker(receive);
        assert!(session.requested_mut().is_err());
        session.prepared(());
        assert!(session.requested_mut().is_err());
        assert!(session.take_ready().is_some());
        assert!(session.requested_mut().is_err());
    }

    #[test]
    fn cancellation_drops_pending_worker_and_prevents_transfer() {
        let mut session = GameSession::<_, (), ()>::new(());
        session.begin_with(|| 1).unwrap();
        let (send, receive) = mpsc::channel();
        session.start_worker(receive);
        session.cancel();
        assert!(send.send(()).is_err());
        assert!(session.take_ready().is_none());
        assert!(session
            .begin_with(|| panic!("cancelled launch read a clock"))
            .is_err());
    }

    #[test]
    fn failure_drops_ready_data_and_prevents_a_second_launch() {
        let mut session = GameSession::<_, (), ()>::new(());
        session.begin_with(|| 1).unwrap();
        let (_, receive) = mpsc::channel();
        session.start_worker(receive);
        session.prepared(());
        session.fail();
        assert!(session.take_ready().is_none());
        assert!(session
            .begin_with(|| panic!("failed launch read a clock"))
            .is_err());
    }
}
