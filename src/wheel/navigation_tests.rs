use super::*;

#[test]
fn audit021_repeat_waits_for_a_published_click_and_never_catches_up() {
    for (button, dir) in [(LEFT, -1), (RIGHT, 1)] {
        let mut c = Control::default();
        let held = Some(LB | button);
        assert_eq!(c.step_at(held, false, 0), Event::Idle);
        assert_eq!(c.step_at(held, true, 480), Event::Turn(dir));
        assert_eq!(c.step_at(held, true, 899), Event::Idle);
        assert_eq!(c.step_at(held, true, 900), Event::Repeat(dir));
        assert_eq!(c.step_at(held, true, 901), Event::Idle);
        assert_eq!(c.step_at(held, true, 1035), Event::Repeat(dir));
        assert_eq!(c.step_at(held, true, 2040), Event::Repeat(dir));
        assert_eq!(c.step_at(held, true, 2041), Event::Idle);
        assert_eq!(c.step_at(held, true, 2115), Event::Repeat(dir));
        assert_eq!(c.step_at(Some(LB), true, 2150), Event::Idle);
        assert_eq!(c.step_at(Some(LB), true, 2550), Event::Idle);
        assert_eq!(c.step_at(Some(0), false, 2560), Event::Release);
    }
}

#[test]
fn audit021_repeat_cancel_release_missing_frame_and_direction_change() {
    let left = Some(LB | LEFT);
    for invalid in [
        None,
        Some(LB | LEFT | RIGHT),
        Some(LB | CIRCLE | LEFT),
        Some(LB | LEFT | 2),
    ] {
        let mut c = Control::default();
        assert_eq!(c.step_at(left, true, 12), Event::Turn(-1));
        assert_eq!(c.step_at(invalid, true, 470), Event::Cancel);
        assert_eq!(c.step_at(Some(0), false, 471), Event::Cancel);
    }
    let mut c = Control::default();
    assert_eq!(c.step_at(left, true, 1), Event::Turn(-1));
    assert_eq!(c.step_at(left, false, 430), Event::Idle);
    assert_eq!(c.step_at(left, true, 431), Event::Idle);
    assert_eq!(c.step_at(Some(LB | RIGHT), true, 440), Event::Turn(1));
    assert_eq!(c.step_at(Some(0), false, 900), Event::Release);
    assert_eq!(c.step_at(Some(LB), true, 920), Event::Idle);
}

fn list() -> Browse {
    let rifle = Gun {
        id: [7, 8],
        hash: 0xF6F0_83A9,
        class: 2,
        worn: false,
        name: "FF-50",
    };
    Browse {
        owner: Owner {
            ped: [1, 2],
            actor: 3,
            inv: 4,
            locker: [5, 6],
        },
        guns: vec![
            rifle,
            Gun {
                id: [9, 10],
                ..rifle
            },
            Gun {
                id: [11, 12],
                hash: 0x5875_B5DC,
                class: 1,
                name: "K17",
                ..rifle
            },
        ],
        index: [None; 5],
        shelf: catalog::Shelf::default(),
    }
}

#[test]
fn audit021_recall_tracks_each_class_by_identity_not_index() {
    let mut memory = Recall::default();
    let mut b = list();
    b.turn(2, -1);
    memory.note(&b, 2);
    b.turn(1, 1);
    memory.note(&b, 1);
    b.guns.swap(0, 1);
    b.index = [None; 5];
    assert!(memory.preview(&mut b, 2));
    assert_eq!(b.target(2).unwrap().id, [9, 10]);
    assert!(memory.preview(&mut b, 1));
    assert_eq!(b.target(1).unwrap().id, [11, 12]);
    b.guns[0].id = [22, 23];
    b.index = [None; 5];
    assert!(!memory.preview(&mut b, 2));
    assert_eq!(b.target(2), None);
    b.owner.inv += 1;
    b.index = [None; 5];
    assert!(!memory.preview(&mut b, 1));
    assert!(!memory.preview(&mut b, 0));
}

#[test]
fn audit021_recall_preview_cannot_apply_or_keep_old_consent() {
    let mut b = list();
    let mut memory = Recall::default();
    b.turn(2, -1);
    memory.note(&b, 2);
    let mut cursor = Cursor::default();
    cursor.force_add = true;
    cursor.confirm_refit = true;
    assert!(cursor.track(&mut b, (-1., 0.)));
    assert!(memory.preview(&mut b, 2));
    assert_eq!(b.target(2).unwrap().id, [9, 10]);
    assert!(!cursor.release_matches((-1., 0.), &b));
    assert!(!cursor.force_add && !cursor.confirm_refit);
    assert!(cursor.track(&mut b, (1., 0.)));
    assert_eq!(b.target(2), None);
    assert_eq!(b.target(1), None);
}
