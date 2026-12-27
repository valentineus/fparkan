//! ArealMap's System logger virtual calls on the game objects.

use super::{PlayerRowCall, IMAGE};
use fparkan_x87::arealmap::system_log::{
    log_number_2cfe0, log_stream_2d360, log_text_2ced0, logger_enabled_2cea0, stream_enabled_2d430,
    write_number_2da30, write_string_2db60, SystemLogHost, SystemNumberLogHost,
    SystemStringFormatter, SystemTextLogHost,
};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::X87Stack;

pub(super) struct GameLogHost(pub(super) PlayerRowCall);

fn unsupported(callee: u32, site: u32, role: &str) -> ! {
    panic!("ArealMap.dll RVA {site:#x}: {role} callee {callee:#x} is unported")
}

fn read_method(heap: &Heap, receiver: u32, slot: u32, site: u32) -> u32 {
    let table = heap.word(receiver, site);
    heap.word(table.wrapping_add(slot), site)
}

// The caller's argument lives only for the duration of this invocation. Nested
// calls use the next free word below it, as separate native stack frames do.
fn with_number_slot<T>(heap: &mut Heap, value: u32, run: impl FnOnce(&mut Heap, u32) -> T) -> T {
    let mut slot = 0x5ff9_0000u32;
    while (0..4).any(|offset| heap.mapped(slot.wrapping_add(offset))) {
        slot = slot.checked_sub(4).expect("ArealMap log stack exhausted");
    }
    heap.blocks.insert(slot, vec![value]);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(heap, slot)));
    heap.blocks
        .remove(&slot)
        .expect("ArealMap log argument slot");
    match result {
        Ok(result) => result,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

impl GameLogHost {
    pub(super) fn stream(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        level: u32,
    ) -> u32 {
        log_stream_2d360(heap, stack, logger, level, IMAGE, self)
            .unwrap_or_else(|record| panic!("ArealMap.dll RVA 0x2d360: {record:x?}"))
    }

    pub(super) fn text(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        text: u32,
    ) -> u32 {
        log_text_2ced0(heap, stack, logger, text, self)
            .unwrap_or_else(|record| panic!("ArealMap.dll RVA 0x2ced0: {record:x?}"))
    }

    pub(super) fn number(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        slot: u32,
    ) -> u32 {
        log_number_2cfe0(heap, stack, logger, slot, self)
            .unwrap_or_else(|record| panic!("ArealMap.dll RVA 0x2cfe0: {record:x?}"))
    }

    fn open_method(&mut self, heap: &mut Heap, logger: u32, method: u32, site: u32) -> u32 {
        match method.wrapping_sub(IMAGE) {
            0x2cb70 => {
                let owner = heap.word(logger.wrapping_add(0x130), 0x2cb70);
                let next = read_method(heap, owner, 0, 0x2cb78);
                self.open_method(heap, owner, next, 0x2cb78)
            }
            callee => unsupported(callee, site, "open"),
        }
    }

    fn close_method(
        &mut self,
        heap: &mut Heap,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> u32 {
        match method.wrapping_sub(IMAGE) {
            0x2cb80 => {
                let owner = heap.word(logger.wrapping_add(0x130), 0x2cb80);
                let next = read_method(heap, owner, 4, 0x2cb88);
                self.close_method(heap, owner, next, stream, 0x2cb88)
            }
            0x2cda0 => {
                if heap.word(logger.wrapping_add(0x11c), 0x2cda0) == 0 {
                    return 0;
                }
                let next = read_method(heap, stream, 4, 0x2cdb0);
                unsupported(next.wrapping_sub(IMAGE), 0x2cdb0, "stream close")
            }
            callee => unsupported(callee, site, "close"),
        }
    }

    pub(super) fn number_value(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        value: u32,
    ) -> u32 {
        with_number_slot(heap, value, |heap, slot| {
            self.number(heap, stack, logger, slot)
        })
    }
}

impl SystemLogHost for GameLogHost {
    type Error = [u32; 6];

    fn open(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        Ok(self.open_method(heap, logger, method, site))
    }

    fn write_2db60(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        write_string_2db60(heap, stack, stream, text, self.0, self)
    }

    fn close(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        Ok(self.close_method(heap, logger, method, stream, site))
    }
}

impl SystemTextLogHost for GameLogHost {
    fn enabled(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error> {
        Ok(match method.wrapping_sub(IMAGE) {
            0x2cea0 => logger_enabled_2cea0(heap, logger),
            0x2d430 => stream_enabled_2d430(heap, logger),
            callee => unsupported(callee, site, "enabled"),
        })
    }

    fn prepare(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        method: u32,
        site: u32,
    ) -> Result<(), Self::Error> {
        match method.wrapping_sub(IMAGE) {
            0x2cb90 => Ok(()),
            callee => unsupported(callee, site, "prepare"),
        }
    }
}

impl SystemNumberLogHost for GameLogHost {
    fn write_2da30(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        value_address: u32,
        _: u32,
    ) -> Result<u32, Self::Error> {
        write_number_2da30(heap, stack, stream, value_address, self.0, self)
    }
}

impl SystemStringFormatter for GameLogHost {
    fn format_2ec3f(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        site: u32,
    ) -> i32 {
        unsupported(0x2ec3f, site, "CRT formatter")
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::system_globals;
    use super::super::{legacy_log_stream, log_insert};
    use super::*;

    const LOGGER: u32 = IMAGE + 0x43420;

    fn host() -> GameLogHost {
        GameLogHost(PlayerRowCall {
            image: IMAGE,
            exception: 0,
            seh: 0,
        })
    }

    fn live_stack() -> X87Stack {
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(1.0_f32.to_bits());
        stack.fld_m32(2.0_f32.to_bits());
        stack
    }

    #[test]
    fn loader_log_sequence_preserves_the_old_stock_snapshot() {
        for linked in [false, true] {
            let mut heap = Heap::default();
            system_globals::initialize(&mut heap);
            let stream = heap.word(LOGGER + 4, 0);
            if linked {
                heap.set_word(stream + 4, LOGGER, 0);
                heap.set_word(LOGGER + 0x12c, 0x8000_0000, 0);
                heap.set_byte(stream + 0x1c, b'x', 0);
                heap.set_byte(stream + 0x1d, 0, 0);
            }
            let mut old = heap.clone();
            let old_stream = legacy_log_stream(&mut old, LOGGER, 0, 0x1e45a);
            let old_stream = log_insert(&mut old, old_stream, 0x2ced0);
            let old_stream = log_insert(&mut old, old_stream, 0x2cfe0);
            let old_stream = log_insert(&mut old, old_stream, 0x2ced0);

            let mut stack = live_stack();
            let before = stack;
            let mut host = host();
            let stream = host.stream(&mut heap, &mut stack, LOGGER, 0);
            let stream = host.text(&mut heap, &mut stack, stream, IMAGE + 0x3ea9c);
            let stream = host.number_value(&mut heap, &mut stack, stream, 19);
            let stream = host.text(&mut heap, &mut stack, stream, IMAGE + 0x3eaac);
            assert_eq!(stream, old_stream);
            assert_eq!(heap, old);
            assert_eq!(stack, before);
        }
    }

    #[test]
    fn rebuild_log_sequence_preserves_the_old_stock_snapshot() {
        let mut heap = Heap::default();
        system_globals::initialize(&mut heap);
        let mut old = heap.clone();
        let old_stream = legacy_log_stream(&mut old, LOGGER, 0, 0x1dc0b);
        let old_stream = log_insert(&mut old, old_stream, 0x2ced0);
        let old_stream = log_insert(&mut old, old_stream, 0x2cfe0);
        let mut stack = live_stack();
        let before = stack;
        let mut host = host();
        let stream = host.stream(&mut heap, &mut stack, LOGGER, 0);
        let stream = host.text(&mut heap, &mut stack, stream, IMAGE + 0x3e764);
        let stream = host.number_value(&mut heap, &mut stack, stream, 42);
        assert_eq!(stream, old_stream);
        assert_eq!(heap, old);
        assert_eq!(stack, before);
    }

    #[test]
    fn nested_number_arguments_have_distinct_scoped_slots() {
        let mut heap = Heap::default();
        with_number_slot(&mut heap, 1, |heap, outer| {
            with_number_slot(heap, 2, |heap, inner| {
                assert_ne!(outer, inner);
                assert_eq!(heap.word(outer, 0), 1);
                assert_eq!(heap.word(inner, 0), 2);
            });
            assert!(!heap.mapped(outer - 4));
        });
        assert!(!heap.mapped(0x5ff9_0000));
    }

    #[test]
    fn number_slot_is_reclaimed_after_error_and_unwind() {
        let mut heap = Heap::default();
        let result: Result<(), ()> = with_number_slot(&mut heap, 1, |_, _| Err(()));
        assert!(result.is_err());
        assert!(!heap.mapped(0x5ff9_0000));
        system_globals::initialize(&mut heap);
        let stream = heap.word(LOGGER + 4, 0);
        heap.set_word(stream + 0x120, 1, 0);
        heap.set_word(stream + 0x128, 0, 0);
        heap.set_word(stream + 0x124, 1, 0);
        let mut stack = live_stack();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            host().number_value(&mut heap, &mut stack, stream, 7)
        }));
        let payload = result.unwrap_err();
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap();
        assert!(
            message.contains("RVA 0x2cb78: open callee 0x2cd50"),
            "{message}"
        );
        assert!(!heap.mapped(0x5ff9_0000));
    }
}
