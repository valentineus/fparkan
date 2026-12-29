use super::{audio::GameVariationSeeds, dispatch_menu, MenuEvent, VariationLaunch};
use std::cell::{Cell, RefCell};

#[test]
fn menu_exit_and_redraw_do_not_read_game_clocks() {
    let reads = Cell::new(0);
    let mut variation = VariationLaunch::default();
    for event in [MenuEvent::None, MenuEvent::Redraw, MenuEvent::Exit] {
        let _ = dispatch_menu(event, |_| {
            variation.start_with(|| {
                reads.set(reads.get() + 1);
                0
            });
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(reads.get(), 0);
    assert!(variation.0.is_none());
}

#[test]
fn launch_reads_current_clocks_after_menu_pause_before_preparation() {
    let now = Cell::new(1_u64);
    let events = RefCell::new(Vec::new());
    let mut variation = VariationLaunch::default();
    let _ = dispatch_menu(MenuEvent::None, |_| unreachable!()).unwrap();
    now.set(3);
    let result = dispatch_menu(MenuEvent::Launch("mission".into()), |mission| {
        assert_eq!(mission, "mission");
        variation.start_with(|| {
            let value = now.get();
            events.borrow_mut().push(value);
            now.set(value + 1);
            value
        });
        events.borrow_mut().push(0); // preparation begins
        Ok(())
    })
    .unwrap();
    assert!(matches!(result, MenuEvent::Redraw));
    assert_eq!(*events.borrow(), [3, 4, 0]);
    let mut expected = [3, 4].into_iter();
    assert_eq!(
        variation.0.take(),
        Some(GameVariationSeeds::from_clocks(|| expected.next().unwrap()))
    );
    assert!(variation.0.is_none());
}

#[test]
fn direct_mission_reads_both_clocks_before_preparation() {
    let events = RefCell::new(Vec::new());
    let mut variation = VariationLaunch::default();
    variation.start_with(|| {
        events.borrow_mut().push(1);
        1
    });
    events.borrow_mut().push(0); // preparation begins
    assert_eq!(*events.borrow(), [1, 1, 0]);
    assert!(variation.0.take().is_some());
}
