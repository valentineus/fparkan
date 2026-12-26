//! iron3d.dll RVA 0x75440 applies the manual-control policy to an owner.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualPolicyState {
    pub kind: u32,
    pub mode: u32,
    pub status: u8,
}

/// Calls issued by the owner. Each callback may change its fields.
pub trait ManualOwnerHost {
    type Error;
    fn set_policy(
        &mut self,
        state: &mut ManualPolicyState,
        mask: u32,
        policy: u32,
    ) -> Result<(), Self::Error>;
    fn set_actor(
        &mut self,
        state: &mut ManualPolicyState,
        group: u32,
        selector: u32,
        value: u32,
    ) -> Result<(), Self::Error>;
    fn command(
        &mut self,
        state: &mut ManualPolicyState,
        command: u32,
        value: u32,
    ) -> Result<(), Self::Error>;
}

/// iron3d.dll RVA 0x75440. Apply the owner's request in callback order.
///
/// # Errors
/// Propagates the first host error, preserving effects from earlier callbacks.
pub fn apply_manual_policy<H: ManualOwnerHost>(
    state: &mut ManualPolicyState,
    request: u32,
    host: &mut H,
) -> Result<(), H::Error> {
    const HERO: u32 = 0x0102_0000;
    match request {
        0 => {
            host.set_actor(state, 6, 7, 0)?;
            let policy = if state.kind == HERO { 2 } else { 1 };
            host.set_policy(state, 0xfff, policy)?;
            host.set_policy(state, 0x10, 1)?;
            state.status = 0;
        }
        1 => {
            if state.kind == HERO {
                host.set_policy(state, 0xfff, 3)?;
            } else {
                let mode = state.mode;
                let first = if mode == 0 { 3 } else { 1 };
                let second = if mode == 0 || mode == 1 { 3 } else { 1 };
                host.set_policy(state, 1, first)?;
                host.set_policy(state, 0x20, second)?;
            }
            if state.mode == 2 {
                host.set_policy(state, 0x10, 1)?;
                host.set_actor(state, 6, 7, 0)?;
                state.status = 0;
            } else {
                host.set_policy(state, 0x10, 3)?;
                host.set_policy(state, 0x80, 3)?;
                host.set_policy(state, 0x40, 3)?;
                host.set_actor(state, 6, 7, 1)?;
                state.status = 1;
            }
            let value = u32::from(state.mode == 0 && state.kind != HERO);
            host.command(state, 0xb3, value)?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    enum Call {
        Policy(u32, u32, u8),
        Actor(u32, u32, u32, u8),
        Io(u32, u32, u8),
    }

    #[derive(Default)]
    struct Recorder {
        calls: Vec<Call>,
        replacement_kind: Option<u32>,
        fail_at: Option<usize>,
    }

    impl ManualOwnerHost for Recorder {
        type Error = usize;
        fn set_policy(
            &mut self,
            state: &mut ManualPolicyState,
            mask: u32,
            policy: u32,
        ) -> Result<(), Self::Error> {
            self.calls.push(Call::Policy(mask, policy, state.status));
            if self.fail_at == Some(self.calls.len()) {
                return Err(self.calls.len());
            }
            if self.replacement_kind.is_some() && mask == 1 {
                state.mode = 2;
                state.status = 0x34;
            }
            Ok(())
        }

        fn set_actor(
            &mut self,
            state: &mut ManualPolicyState,
            group: u32,
            selector: u32,
            value: u32,
        ) -> Result<(), Self::Error> {
            self.calls
                .push(Call::Actor(group, selector, value, state.status));
            if let Some(kind) = self.replacement_kind {
                state.mode = 0;
                state.kind = kind;
                state.status = 0x56;
            }
            Ok(())
        }

        fn command(
            &mut self,
            state: &mut ManualPolicyState,
            command: u32,
            value: u32,
        ) -> Result<(), Self::Error> {
            self.calls.push(Call::Io(command, value, state.status));
            Ok(())
        }
    }

    #[test]
    fn stops_on_the_first_host_error() {
        let mut host = Recorder {
            fail_at: Some(2),
            ..Recorder::default()
        };
        let mut state = ManualPolicyState {
            kind: 0,
            mode: 0,
            status: 0x42,
        };
        assert_eq!(apply_manual_policy(&mut state, 1, &mut host), Err(2));
        assert_eq!(
            host.calls,
            [Call::Policy(1, 3, 0x42), Call::Policy(0x20, 3, 0x42)]
        );
        assert_eq!(state.status, 0x42);
    }

    #[test]
    fn matches_native_owner_sequences() {
        use Call::{Actor as A, Io as I, Policy as P};
        const HERO: u32 = 0x0102_0000;
        let cases = [
            (
                HERO,
                0,
                1,
                0,
                1,
                vec![
                    P(0xfff, 3, 0),
                    P(0x10, 3, 0),
                    P(0x80, 3, 0),
                    P(0x40, 3, 0),
                    A(6, 7, 1, 0),
                    I(0xb3, 0, 1),
                ],
            ),
            (
                HERO,
                0,
                0,
                1,
                0,
                vec![A(6, 7, 0, 1), P(0xfff, 2, 1), P(0x10, 1, 1)],
            ),
            (
                0,
                0,
                1,
                0,
                1,
                vec![
                    P(1, 3, 0),
                    P(0x20, 3, 0),
                    P(0x10, 3, 0),
                    P(0x80, 3, 0),
                    P(0x40, 3, 0),
                    A(6, 7, 1, 0),
                    I(0xb3, 1, 1),
                ],
            ),
            (
                0,
                1,
                1,
                0,
                1,
                vec![
                    P(1, 1, 0),
                    P(0x20, 3, 0),
                    P(0x10, 3, 0),
                    P(0x80, 3, 0),
                    P(0x40, 3, 0),
                    A(6, 7, 1, 0),
                    I(0xb3, 0, 1),
                ],
            ),
            (
                0,
                2,
                1,
                1,
                0,
                vec![
                    P(1, 1, 1),
                    P(0x20, 1, 1),
                    P(0x10, 1, 1),
                    A(6, 7, 0, 1),
                    I(0xb3, 0, 0),
                ],
            ),
            (
                0,
                2,
                0,
                1,
                0,
                vec![A(6, 7, 0, 1), P(0xfff, 1, 1), P(0x10, 1, 1)],
            ),
            (0, 0, 2, 0x6a, 0x6a, vec![]),
            (
                0,
                3,
                1,
                0,
                1,
                vec![
                    P(1, 1, 0),
                    P(0x20, 1, 0),
                    P(0x10, 3, 0),
                    P(0x80, 3, 0),
                    P(0x40, 3, 0),
                    A(6, 7, 1, 0),
                    I(0xb3, 0, 1),
                ],
            ),
            (
                HERO,
                2,
                1,
                0x12,
                0,
                vec![
                    P(0xfff, 3, 0x12),
                    P(0x10, 1, 0x12),
                    A(6, 7, 0, 0x12),
                    I(0xb3, 0, 0),
                ],
            ),
        ];
        for (kind, mode, request, before, after, expected) in cases {
            let mut state = ManualPolicyState {
                kind,
                mode,
                status: before,
            };
            let mut host = Recorder::default();
            apply_manual_policy(&mut state, request, &mut host).unwrap();
            assert_eq!(
                state.status, after,
                "kind={kind:x} mode={mode} request={request}"
            );
            assert_eq!(
                host.calls, expected,
                "kind={kind:x} mode={mode} request={request}"
            );
        }
    }

    #[test]
    fn reloads_owner_fields_after_callbacks() {
        for (kind, command) in [(0, 1), (0x0102_0000, 0)] {
            let mut state = ManualPolicyState {
                kind: 0,
                mode: 0,
                status: 0x12,
            };
            let mut host = Recorder {
                replacement_kind: Some(kind),
                ..Recorder::default()
            };
            apply_manual_policy(&mut state, 1, &mut host).unwrap();
            assert_eq!(
                state,
                ManualPolicyState {
                    kind,
                    mode: 0,
                    status: 0
                }
            );
            assert_eq!(
                host.calls,
                [
                    Call::Policy(1, 3, 0x12),
                    Call::Policy(0x20, 3, 0x34),
                    Call::Policy(0x10, 1, 0x34),
                    Call::Actor(6, 7, 0, 0x34),
                    Call::Io(0xb3, command, 0),
                ]
            );
        }
    }
}
