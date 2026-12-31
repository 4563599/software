use super::*;

#[test]
fn locked_destination_preserves_active_profile() {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    let (_tmp, s) = fixture();
    cycle(&s, Slot::B);
    let _held = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(s.parked(Slot::A))
        .unwrap();
    let view = s.inspect().unwrap();
    assert!(s.switch(&view, Slot::A, closed).is_err());
    let v = s.inspect().unwrap();
    assert_eq!(v.current, Some(Slot::B));
    assert!(!v.recovery);
    assert_eq!(
        fs::read_to_string(s.parked(Slot::A).join("fixture")).unwrap(),
        "A"
    );
}

fn fixture() -> (tempfile::TempDir, Store) {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let store = Store::new(tmp.path().join("DemoClient"));
    fs::create_dir(&store.live).unwrap();
    fs::write(store.live.join("fixture"), "A").unwrap();
    (tmp, store)
}

fn closed() -> io::Result<()> {
    Ok(())
}
fn busy() -> io::Result<()> {
    Err(Error::other("simulated busy client"))
}

fn cycle(store: &Store, s: Slot) {
    store.switch(&store.inspect().unwrap(), s, closed).unwrap();
    let view = store.inspect().unwrap();
    assert_eq!(view.current, Some(s));
    assert!(!view.recovery);
}

#[test]
fn read_only_and_noop_do_not_initialize() {
    let (_tmp, s) = fixture();
    let view = s.inspect().unwrap();
    assert!(!view.managed);
    assert!(view.modified[0].is_some());
    cycle(&s, Slot::A);
    assert!(!s.root.exists());
}

#[test]
fn four_slots_return_the_original_directories() {
    let (_tmp, s) = fixture();
    let a = identity(&s.live).unwrap();
    for slot in [Slot::B, Slot::C, Slot::D] {
        cycle(&s, slot);
        assert_eq!(fs::read_dir(&s.live).unwrap().count(), 0);
        fs::write(s.live.join("fixture"), slot.label()).unwrap();
    }
    for slot in [Slot::A, Slot::D, Slot::B, Slot::C, Slot::A] {
        cycle(&s, slot);
        assert_eq!(
            fs::read_to_string(s.live.join("fixture")).unwrap(),
            slot.label()
        );
    }
    assert_eq!(a, identity(&s.live).unwrap());
}

#[test]
fn running_client_blocks_before_first_write() {
    let (_tmp, s) = fixture();
    assert!(s.switch(&s.inspect().unwrap(), Slot::C, busy).is_err());
    assert!(!s.root.exists());
}

#[test]
fn stale_screen_and_concurrent_instance_cannot_switch() {
    let (_tmp, s) = fixture();
    let stale = s.inspect().unwrap();
    cycle(&s, Slot::B);
    assert!(s.switch(&stale, Slot::C, closed).is_err());
    let _lock = s.lock().unwrap();
    assert!(s.switch(&s.inspect().unwrap(), Slot::C, closed).is_err());
    assert_eq!(s.inspect().unwrap().current, Some(Slot::B));
}

#[test]
fn failed_second_move_rolls_back() {
    let (_tmp, s) = fixture();
    let calls = std::cell::Cell::new(0);
    let result = s.switch(&s.inspect().unwrap(), Slot::B, || {
        calls.set(calls.get() + 1);
        if calls.get() == 3 { busy() } else { closed() }
    });
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(s.live.join("fixture")).unwrap(), "A");
    assert!(!s.inspect().unwrap().recovery);
}

fn interrupted(s: &Store, moves: usize) {
    let v = s.inspect().unwrap();
    s.initialize(&v).unwrap();
    let v = s.inspect().unwrap();
    write_new(
        &s.root.join(JOURNAL),
        &Journal {
            from: Slot::A,
            to: Slot::D,
        },
    )
    .unwrap();
    if moves >= 1 {
        rename_directory(&s.live, &s.parked(Slot::A), &v.ids[0]).unwrap();
    }
    if moves >= 2 {
        rename_directory(&s.parked(Slot::D), &s.live, &v.ids[3]).unwrap();
    }
}

#[test]
fn recovery_is_explicit_at_all_three_crash_points() {
    for moves in 0..=2 {
        let (_tmp, s) = fixture();
        interrupted(&s, moves);
        let v = s.inspect().unwrap();
        assert!(v.recovery);
        assert!(s.switch(&v, Slot::C, closed).is_err());
        assert!(s.recover(&v, busy).is_err());
        s.recover(&v, closed).unwrap();
        assert_eq!(
            s.inspect().unwrap().current,
            Some(if moves == 2 { Slot::D } else { Slot::A })
        );
        cycle(&s, Slot::A);
        assert_eq!(fs::read_to_string(s.live.join("fixture")).unwrap(), "A");
    }
}

#[test]
fn foreign_directory_after_crash_is_never_overwritten() {
    let (_tmp, s) = fixture();
    interrupted(&s, 1);
    let v = s.inspect().unwrap();
    fs::create_dir(&s.live).unwrap();
    fs::write(s.live.join("foreign"), "untouched").unwrap();
    assert!(s.recover(&v, closed).is_err());
    assert_eq!(
        fs::read_to_string(s.live.join("foreign")).unwrap(),
        "untouched"
    );
    assert_eq!(
        fs::read_to_string(s.parked(Slot::A).join("fixture")).unwrap(),
        "A"
    );
}

#[test]
fn replaced_archive_and_invalid_index_are_refused() {
    let (_tmp, s) = fixture();
    cycle(&s, Slot::B);
    fs::rename(s.parked(Slot::C), s.root.join("unrelated")).unwrap();
    fs::create_dir(s.parked(Slot::C)).unwrap();
    assert!(s.inspect().is_err());
    fs::write(s.root.join(INDEX), "not json").unwrap();
    assert!(s.inspect().is_err());
}

#[test]
fn refuses_unmanaged_store_or_non_directory_target() {
    let (_tmp, s) = fixture();
    let v = s.inspect().unwrap();
    fs::create_dir(&s.root).unwrap();
    fs::write(s.root.join("existing"), "retain").unwrap();
    assert!(s.switch(&v, Slot::D, closed).is_err());
    assert!(rename_directory(&s.live, &s.root.join("existing"), &v.ids[0]).is_err());
    assert_eq!(
        fs::read_to_string(s.root.join("existing")).unwrap(),
        "retain"
    );
}
