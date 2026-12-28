use super::*;
use std::cell::RefCell;

const IDS: [u8; 2] = [117, 118];
const ADJUST: Edit = Edit::Set {
    press: Some(12),
    rapid: Some(true),
    down: Some(3),
    up: Some(4),
};

struct Mock {
    state: RefCell<State>,
    dir: PathBuf,
}
struct State {
    keys: [[u16; 5]; 2], // release, press, rapid, up, down
    profile: u8,
    writes: usize,
    fail: usize,
    disconnect: bool,
    online: bool,
}
impl Mock {
    fn new(name: &str) -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "rustsynapse-groups-{name}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        Self {
            state: RefCell::new(State {
                keys: [
                    [31122, 32760, 0, 1638, 1638],
                    [62000, 65535, 0, 65535, 3276],
                ],
                profile: 42,
                writes: 0,
                fail: 0,
                disconnect: false,
                online: true,
            }),
            dir,
        }
    }
    fn exchange(&self, p: &Packet) -> Result<Vec<u8>, String> {
        let mut state = self.state.borrow_mut();
        if !state.online {
            return Err("Déconnecté".into());
        }
        match (p[7], p[8]) {
            (0, 0x82) => return Ok(b"TEST-02A6".to_vec()),
            (5, 0x84) => return Ok(vec![1]),
            (5, 0x88) => {
                let mut reply = vec![1, 0, 0, 0, 64];
                reply.extend([state.profile; 16]);
                return Ok(reply);
            }
            _ => {}
        }
        let header = &p[9..12];
        assert_eq!(&header[..2], &[0, 1]);
        let key = &mut state.keys[usize::from(header[2] - 117)];
        let get = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
        let mut reply = header.to_vec();
        match (p[7], p[8]) {
            (2, 0x99) => {
                reply.extend(key[0].to_be_bytes());
                reply.extend(key[1].to_be_bytes());
                return Ok(reply);
            }
            (2, 0x9a) => {
                reply.push(key[2] as u8);
                reply.extend(key[3].to_be_bytes());
                reply.extend(key[4].to_be_bytes());
                return Ok(reply);
            }
            (2, 0x19) => {
                key[0] = get(12);
                key[1] = get(14);
            }
            (2, 0x1a) => {
                key[2] = u16::from(p[12]);
                key[3] = get(13);
                key[4] = get(15);
            }
            _ => panic!("unexpected command"),
        }
        state.writes += 1;
        if state.writes == state.fail {
            state.online = !state.disconnect;
            return Err("Accusé perdu".into());
        }
        Ok(vec![])
    }
    fn keyboard(&self) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String> + '_> {
        Session {
            pid: PID,
            device: Device::Keyboard,
            exchange: |p: &Packet| self.exchange(p),
        }
    }
}
impl Drop for Mock {
    fn drop(&mut self) {
        if let Ok(dirs) = fs::read_dir(&self.dir) {
            for dir in dirs.flatten() {
                if let Ok(files) = fs::read_dir(dir.path()) {
                    for file in files.flatten() {
                        let _ = fs::remove_file(file.path());
                    }
                    let _ = fs::remove_dir(dir.path());
                }
            }
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

#[test]
fn selective_edit_keeps_other_thresholds_exact_and_can_restore() {
    let mock = Mock::new("preserve");
    let io = mock.keyboard();
    let dir = &mock.dir;
    let before = io.read_analog_group(&IDS, dir).unwrap();
    let edit = Edit::Set {
        press: None,
        rapid: Some(true),
        up: None,
        down: None,
    };
    let changes = before.changes(edit).unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1].after.press, 40);
    assert_eq!(mock.state.borrow().writes, 0);
    let initial = mock.state.borrow().keys;
    let changed = io.apply_analog_group(&before, edit, dir, || false).unwrap();
    assert_eq!(mock.state.borrow().writes, 2);
    assert_eq!(mock.state.borrow().keys[1], [62000, 65535, 1, 65535, 3276]);
    assert!(changed.changes(edit).unwrap().is_empty());
    let restored = io
        .apply_analog_group(&changed, Edit::Restore, dir, || false)
        .unwrap();
    assert!(restored.same_settings(&before));
    assert_eq!(mock.state.borrow().keys, initial);
    assert!(!restored.pending());
}

#[test]
fn stale_profile_duplicates_or_unconfirmed_input_do_not_write() {
    let mock = Mock::new("profile");
    let io = mock.keyboard();
    let dir = &mock.dir;
    for ids in [&[][..], &[118, 118], &[255]] {
        assert!(io.read_analog_group(ids, dir).is_err());
    }
    let before = io.read_analog_group(&IDS, dir).unwrap();
    assert!(
        io.apply_analog_group(&before, ADJUST, dir, || true)
            .is_err()
    );
    mock.state.borrow_mut().profile += 1;
    assert!(
        io.apply_analog_group(&before, ADJUST, dir, || false)
            .is_err()
    );
    mock.state.borrow_mut().profile -= 1;
    mock.state.borrow_mut().keys[1][0] += 1;
    assert!(
        io.apply_analog_group(&before, ADJUST, dir, || false)
            .is_err()
    );
    assert_eq!(mock.state.borrow().writes, 0);
}

#[test]
fn lost_ack_at_any_step_rolls_back_both_thresholds() {
    for step in 1..=4 {
        let mock = Mock::new("lost-ack");
        let io = mock.keyboard();
        let dir = &mock.dir;
        let before = io.read_analog_group(&IDS, dir).unwrap();
        mock.state.borrow_mut().fail = step;
        assert!(
            io.apply_analog_group(&before, ADJUST, dir, || false)
                .is_err()
        );
        let restored = io.read_analog_group(&IDS, dir).unwrap();
        assert!(before.same_settings(&restored));
        assert!(!restored.pending());
        assert_eq!(mock.state.borrow().writes, step * 2);
    }
}

#[test]
fn interrupted_command_recovers_only_known_changes_on_its_own_profile() {
    let mock = Mock::new("interrupted");
    let io = mock.keyboard();
    let dir = &mock.dir;
    let before = io.read_analog_group(&IDS, dir).unwrap();
    mock.state.borrow_mut().fail = 3;
    mock.state.borrow_mut().disconnect = true;
    assert!(
        io.apply_analog_group(&before, ADJUST, dir, || false)
            .is_err()
    );
    mock.state.borrow_mut().online = true;
    mock.state.borrow_mut().profile += 1;
    assert!(!io.read_analog_group(&IDS, dir).unwrap().pending());
    mock.state.borrow_mut().profile -= 1;
    mock.state.borrow_mut().keys[0][0] += 1;
    let unknown = io.read_analog_group(&[118], dir).unwrap();
    assert!(unknown.pending());
    assert!(
        io.apply_analog_group(&unknown, Edit::Recover, dir, || false)
            .is_err()
    );
    assert_eq!(mock.state.borrow().writes, 3);
    mock.state.borrow_mut().keys[0][0] -= 1;
    let pending = io.read_analog_group(&[118], dir).unwrap();
    assert_eq!(pending.changes(Edit::Recover).unwrap().len(), 2);
    let restored = io
        .apply_analog_group(&pending, Edit::Recover, dir, || false)
        .unwrap();
    assert!(before.same_settings(&restored));
    assert!(!restored.pending());
}

#[test]
fn roundtrip_guard_cannot_restore_a_later_unrelated_change() {
    let mock = Mock::new("roundtrip");
    let io = mock.keyboard();
    let dir = &mock.dir;
    let before = io.read_analog_group(&IDS, dir).unwrap();
    let edit = Edit::Set {
        press: Some(19),
        rapid: None,
        down: None,
        up: None,
    };
    assert!(before.trial_needs_restore(dir).is_err());
    before.begin_trial(dir, edit).unwrap();
    assert!(before.begin_trial(dir, edit).is_err());
    let after = io.apply_analog_group(&before, edit, dir, || false).unwrap();
    assert!(after.trial_needs_restore(dir).unwrap());
    assert!(after.finish_trial(dir).is_err());
    let mut external = after.clone();
    external.keys[0].current.press += 1;
    assert!(external.trial_needs_restore(dir).is_err());
    let restored = io
        .apply_analog_group(&after, Edit::Restore, dir, || false)
        .unwrap();
    restored.finish_trial(dir).unwrap();
    assert!(restored.trial_needs_restore(dir).is_err());
}
