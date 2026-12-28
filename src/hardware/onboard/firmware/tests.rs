use super::*;
use std::cell::RefCell;
use storage::allocation;

const TARGET: Target = Target {
    device: Device::Keyboard,
    id: 118,
    shifted: false,
};
const ORIGINAL: Action = Action([2, 2, 0, 64, 0, 0, 0]);
const OTHER: Action = Action([2, 2, 0, 58, 0, 0, 0]);

#[derive(Default)]
struct Fake {
    keys: [Option<Action>; 2],
    slots: [Option<Vec<u8>>; 2],
    guid: u8,
    fail: Option<(u8, u8)>,
    fail_second_chunk: bool,
    deletes: usize,
    writes: usize,
    leaked_memory: u32,
    reference: Option<(u8, u8, Action)>,
    // Test a keyboard that retains the deleted block on the next allocation.
    residue: Option<Vec<u8>>,
    keep: bool,
    bad_charge: bool,
    no_other: bool,
}

impl Fake {
    fn exchange(&mut self, p: &Packet) -> Result<Vec<u8>, String> {
        let args = &p[9..9 + usize::from(p[6])];
        let command = (p[7], p[8]);
        let count = self.slots.iter().flatten().count();
        let first = if self.no_other { 1 } else { 2 };
        let slot = || usize::from(args[1] - first);
        if p[8] < 128 {
            self.writes += 1;
        }
        let result = match command {
            (0, 0x82) => b"TEST-02A6".to_vec(),
            (5, 0x84) => vec![1],
            (5, 0x88) => {
                assert_eq!(p[6], 69);
                let mut reply = vec![1, 0, 0, 0, 64];
                reply.extend([self.guid + 1; 16]);
                reply
            }
            (2, 0x9e | 0x8d) => {
                let mut reply = args[..3].to_vec();
                reply.extend(
                    match (args[1], args[2]) {
                        (118 | 119, 0) => self.keys[usize::from(args[1] - 118)].unwrap_or(ORIGINAL),
                        (118 | 119, 1) | (112, 0) => OTHER,
                        _ => self
                            .reference
                            .filter(|(id, layer, _)| *id == args[1] && *layer == args[2])
                            .map_or(OTHER, |r| r.2),
                    }
                    .0,
                );
                reply
            }
            (2, 0x0d) => {
                let i = usize::from(args[1] - 118);
                let value = Action::parse(args, [1, args[1], 0]).unwrap();
                assert!(value == ORIGINAL || value.macro_id() == Some(i as u8 + first));
                self.keys[i] = Some(value);
                Vec::new()
            }
            (6, 0x8e) => {
                let mut reply = vec![255, 255];
                let free = 167672u32 - self.leaked_memory;
                let recyclable = 167672u32 - count as u32 * (528 + u32::from(self.bad_charge))
                    + self.deletes as u32 * 167152;
                reply.extend(176072u32.to_be_bytes());
                reply.extend(free.to_be_bytes());
                reply.extend(recyclable.to_be_bytes());
                reply
            }
            (6, 0x80) => vec![0, first - 1 + count as u8],
            (6, 0x8b) => {
                let mut reply = vec![0, 0, 0, 0];
                if !self.no_other {
                    reply.extend([0, 1]);
                }
                for (i, s) in self.slots.iter().enumerate() {
                    if s.is_some() {
                        reply.extend([0, first + i as u8]);
                    }
                }
                assert_eq!(reply.len(), args.len());
                reply
            }
            (6, 8) => {
                assert_eq!(args, [0, args[1], 0, 0, 2, 0]);
                assert!(self.slots[slot()].is_none());
                self.slots[slot()] = Some(self.residue.take().unwrap_or_default());
                Vec::new()
            }
            (6, 9) => {
                let data = self.slots[slot()].as_mut().unwrap();
                let offset = u32::from_be_bytes(args[2..6].try_into().unwrap()) as usize;
                assert_eq!(args[..7], header(args[1], offset, args.len() - 7));
                assert!(offset <= data.len());
                if self.fail_second_chunk && offset != 0 {
                    return Err("interrupted chunk".into());
                }
                let end = offset + args.len() - 7;
                data.resize(data.len().max(end), 255);
                data[offset..end].copy_from_slice(&args[7..]);
                Vec::new()
            }
            (6, 0x88) => {
                assert_eq!(args[0], 0);
                let mut reply = vec![0, args[1]];
                assert!(self.slots[slot()].is_some());
                reply.extend(512u32.to_be_bytes());
                reply
            }
            (6, 0x89) => {
                let offset = u32::from_be_bytes(args[2..6].try_into().unwrap()) as usize;
                assert_eq!(args[..7], header(args[1], offset, args.len() - 7));
                let mut reply = args[..7].to_vec();
                let mut block = self.slots[slot()].clone().unwrap();
                block.resize(508, 255);
                reply.extend_from_slice(&block[offset..offset + args.len() - 7]);
                reply
            }
            (6, 3) => {
                assert_eq!(args, [0, args[1]]);
                assert_eq!(self.keys[slot()].unwrap_or(ORIGINAL), ORIGINAL);
                let old = self.slots[slot()].take().unwrap();
                if self.keep {
                    self.residue = Some(old);
                }
                self.deletes += 1;
                Vec::new()
            }
            _ => panic!("unexpected command {command:?}"),
        };
        if self.fail == Some(command) {
            self.fail = None;
            return Err("lost ACK".into());
        }
        Ok(result)
    }
}

fn temp() -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "rustsynapse-fw-{n}-{:?}",
        std::thread::current().id()
    ))
}

fn program() -> Vec<Step> {
    [Step::Key(65, true), Step::Delay(25), Step::Key(65, false)].repeat(16)
}

#[test]
fn uses_hid_usages_button_masks_and_big_endian_delays() {
    use Step::*;
    assert_eq!(
        encode(&[
            Key(20, true),
            Delay(50),
            Key(20, false),
            Mouse(1, true),
            Mouse(3, true),
            Mouse(1, false),
            Mouse(3, false),
            Wheel(-1),
            Wheel(1),
            Delay(256),
            Delay(65536)
        ])
        .unwrap(),
        [
            1, 20, 17, 50, 2, 20, 8, 1, 8, 5, 8, 4, 8, 0, 10, 255, 10, 1, 18, 1, 0, 19, 1, 0, 0
        ]
    );
    for invalid in [
        vec![Delay(20)],
        vec![Key(7, true)],
        vec![Mouse(1, false)],
        vec![Wheel(0)],
        vec![Mouse(1, true), Mouse(1, true), Mouse(1, false)],
        vec![Wheel(1), Delay(600001)],
        vec![
            Key(226, true),
            Key(61, true),
            Key(61, false),
            Key(226, false),
        ],
    ] {
        assert!(encode(&invalid).is_err());
    }
    assert_eq!(
        (allocation(1), allocation(256), allocation(257)),
        (512, 512, 768)
    );
}

#[test]
fn restores_owned_slot_only_and_checks_both_layers() {
    let dev = RefCell::new(Fake::default());
    let s = Session {
        device: Device::Keyboard,
        pid: 0x02a6,
        exchange: |p: &Packet| dev.borrow_mut().exchange(p),
    };
    let dir = temp();
    let before = s.inspect(TARGET, &dir).unwrap();
    let original = s.macro_storage().unwrap();
    assert!(s.install_macro(before, &program(), &dir, &|| true).is_err());
    assert_eq!(dev.borrow().writes, 0);
    let active = s
        .install_macro(before, &program(), &dir, &|| false)
        .unwrap();
    assert_eq!(active.action().macro_id(), Some(2));
    assert_eq!(active.sibling(), OTHER);
    assert!(!active.writable());
    assert!(has_backup(active, &dir));
    assert_eq!(s.macro_storage().unwrap().ids, [1, 2]);
    assert!(s.change(active, ORIGINAL, &dir, || false).is_err());
    assert!(s.restore_macro(active, &dir, &|| true).is_err());
    dev.borrow_mut().guid = 1;
    assert!(s.restore_macro(active, &dir, &|| false).is_err());
    dev.borrow_mut().guid = 0;
    dev.borrow_mut().slots[0].as_mut().unwrap()[0] = 7;
    assert!(s.restore_macro(active, &dir, &|| false).is_err());
    assert_eq!(dev.borrow().deletes, 0);
    dev.borrow_mut().slots[0].as_mut().unwrap()[0] = 1;
    dev.borrow_mut().fail = Some((6, 3));
    let after = s.restore_macro(active, &dir, &|| false).unwrap();
    assert_eq!(after.action(), before.action());
    assert_eq!(after.sibling(), before.sibling());
    assert_eq!(after.original(), Some(ORIGINAL));
    assert_eq!(s.macro_storage().unwrap(), original);
    assert_eq!(dev.borrow().deletes, 1);
    assert!(!has_backup(after, &dir));
    assert!(s.restore_macro(after, &dir, &|| false).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn restores_two_keys_in_either_order_without_deleting_the_other_macro() {
    for order in [[0, 1], [1, 0]] {
        let dev = RefCell::new(Fake::default());
        let s = Session {
            device: Device::Keyboard,
            pid: 0x02a6,
            exchange: |p: &Packet| dev.borrow_mut().exchange(p),
        };
        let dir = temp();
        let storage = s.macro_storage().unwrap();
        let active = [118, 119].map(|id| {
            let before = s.inspect(Target { id, ..TARGET }, &dir).unwrap();
            s.install_macro(before, &program(), &dir, &|| false)
                .unwrap()
        });
        assert_eq!(s.macro_storage().unwrap().ids, [1, 2, 3]);
        for i in order {
            let after = s.restore_macro(active[i], &dir, &|| false).unwrap();
            assert_eq!(after.action(), ORIGINAL);
            assert!(!has_backup(after, &dir));
        }
        assert_eq!(s.macro_storage().unwrap(), storage);
        assert_eq!(dev.borrow().deletes, 2);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn recovers_partial_upload_and_lost_ack_at_each_stage() {
    for fail in [Some((6, 8)), Some((6, 9)), Some((2, 0x0d)), None] {
        let dev = RefCell::new(Fake {
            fail,
            fail_second_chunk: fail.is_none(),
            ..Fake::default()
        });
        let s = Session {
            device: Device::Keyboard,
            pid: 0x02a6,
            exchange: |p: &Packet| dev.borrow_mut().exchange(p),
        };
        let dir = temp();
        let before = s.inspect(TARGET, &dir).unwrap();
        let storage = s.macro_storage().unwrap();
        let e = s
            .install_macro(before, &program(), &dir, &|| false)
            .unwrap_err();
        assert!(e.contains("restaurées et vérifiées"), "{e}");
        assert_eq!(dev.borrow().deletes, 1);
        assert_eq!(s.macro_storage().unwrap(), storage);
        assert_eq!(s.inspect(TARGET, &dir).unwrap().action(), ORIGINAL);
        assert!(!has_backup(before, &dir));
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn interrupted_session_can_resume_and_does_not_hide_unreleased_memory() {
    let dev = RefCell::new(Fake::default());
    let s = Session {
        device: Device::Keyboard,
        pid: 0x02a6,
        exchange: |p: &Packet| dev.borrow_mut().exchange(p),
    };
    let dir = temp();
    let before = s.inspect(TARGET, &dir).unwrap();
    assert!(
        s.install_macro(before, &program(), &dir, &|| dev.borrow().writes > 0)
            .is_err()
    );
    assert!(has_backup(before, &dir));
    assert_eq!(dev.borrow().deletes, 0);
    let current = s.inspect(TARGET, &dir).unwrap();
    let after = s.restore_macro(current, &dir, &|| false).unwrap();
    let active = s.install_macro(after, &program(), &dir, &|| false).unwrap();
    dev.borrow_mut().leaked_memory = 64;
    assert!(
        s.restore_macro(active, &dir, &|| false)
            .unwrap_err()
            .contains("compteurs")
    );
    assert!(has_backup(active, &dir));
    dev.borrow_mut().leaked_memory = 0;
    let another = s.inspect(Target { id: 119, ..TARGET }, &dir).unwrap();
    assert!(
        s.install_macro(another, &program(), &dir, &|| false)
            .unwrap_err()
            .contains("Termine la restauration")
    );
    s.restore_macro(s.inspect(TARGET, &dir).unwrap(), &dir, &|| false)
        .unwrap();
    assert_eq!(dev.borrow().deletes, 2);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn refuses_other_models_and_ambiguous_slots() {
    let mut s = Session {
        device: Device::Keyboard,
        pid: 0x0290,
        exchange: |p: &Packet| {
            Ok(match (p[7], p[8]) {
                (6, 0x80) => vec![0, 2],
                (6, 0x8e) => vec![255, 255, 0, 1, 0, 0, 0, 0, 2, 0, 0, 0, 2, 0],
                (6, 0x8b) => vec![0, 0, 0, 0, 0, 1, 0, 1],
                _ => panic!("unexpected command"),
            })
        },
    };
    assert!(s.macro_storage().unwrap_err().contains("Huntsman"));
    s.pid = 0x02a6;
    assert!(s.macro_storage().unwrap_err().contains("dupliqué"));
}

#[test]
fn recycled_huntsman_trial_requires_the_exact_pulse_journal_and_charge() {
    let old = [1, 63, 17, 30, 2, 63];
    let last = [1, 114, 17, 80, 2, 114];
    let dir = Path::new("test-huntsman");
    let storage = Storage {
        ids: vec![],
        max_id: u16::MAX,
        total: 176072,
        free: 167672,
        recyclable: 501976,
    };
    let mut state = Storage {
        ids: vec![1],
        recyclable: 501448,
        ..storage.clone()
    };
    let mut saved = Journal {
        record: Record {
            target: TARGET,
            identity: 5,
            slot: 1,
            action: ORIGINAL,
        },
        sibling: ORIGINAL,
        profile: Profile::Keyboard([1; 16]),
        guarded: true,
        steps: vec![Step::Key(114, true), Step::Delay(80), Step::Key(114, false)],
        storage,
    };
    assert!(saved.known_trial_residue(dir, &state, &old));
    assert!(saved.known_trial_residue(dir, &state, &last));
    assert!(!saved.known_trial_residue(Path::new("affectations"), &state, &old));
    assert!(!saved.known_trial_residue(dir, &state, &[1, 63, 17, 31, 2, 63]));
    state.recyclable += 1;
    assert!(!saved.known_trial_residue(dir, &state, &last));
    state.recyclable -= 1;
    state.ids.push(2);
    assert!(!saved.known_trial_residue(dir, &state, &old));
    state.ids.pop();
    saved.record.target.shifted = true;
    assert!(saved.known_trial_residue(dir, &state, &last));
    saved.record.target.id = 119;
    assert!(!saved.known_trial_residue(dir, &state, &old));
    saved.record.target = TARGET;
    saved.storage.ids.push(1);
    assert!(!saved.known_trial_residue(dir, &state, &last));
}

fn keyboard(dev: &RefCell<Fake>) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String> + '_> {
    Session {
        device: Device::Keyboard,
        pid: 0x02a6,
        exchange: move |p: &Packet| dev.borrow_mut().exchange(p),
    }
}

fn single_key() -> [Step; 2] {
    [Step::Key(66, true), Step::Key(66, false)]
}

#[test]
fn normal_editor_migrates_a_verified_trial_and_clears_the_shorter_tail() {
    let root = temp();
    let dir = root.join("affectations");
    let trial = root.join("test-huntsman");
    let dev = RefCell::new(Fake {
        no_other: true,
        keep: true,
        residue: Some(vec![1, 114, 17, 80, 2, 114]),
        ..Default::default()
    });
    let s = keyboard(&dev);
    let initial = s.inspect(TARGET, &dir).unwrap();
    // Simulate the original test journal's validated records on both layers.
    fs::create_dir_all(&trial).unwrap();
    for shifted in [false, true] {
        let r = Record {
            target: Target { shifted, ..TARGET },
            action: ORIGINAL,
            ..initial.record
        };
        preserve(&trial, r).unwrap();
    }
    let active = s
        .install_macro(initial, &single_key(), &dir, &|| false)
        .unwrap();
    assert_eq!(
        dev.borrow().slots[0].as_deref().unwrap(),
        [1, 66, 2, 66, 255, 255]
    );
    assert_eq!(active.action().macro_id(), Some(1));
    let after = s.restore_macro(active, &dir, &|| false).unwrap();
    assert!(s.macro_storage().unwrap().ids.is_empty());
    assert_eq!(after.sibling(), initial.sibling());
    assert_eq!(after.action(), initial.action());
    // The following two copies use only the ordinary release receipt.
    fs::remove_dir_all(&trial).unwrap();
    let later = keyboard(&dev);
    let a = later
        .install_macro(after, &program(), &dir, &|| false)
        .unwrap();
    let b = later.restore_macro(a, &dir, &|| false).unwrap();
    let c = later
        .install_macro(b, &single_key(), &dir, &|| false)
        .unwrap();
    assert!(
        dev.borrow().slots[0].as_ref().unwrap()[4..]
            .iter()
            .all(|&b| b == 255)
    );
    later.restore_macro(c, &dir, &|| false).unwrap();
    assert_eq!(dev.borrow().deletes, 3);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn never_claim_unknown_occupied_bytes_even_if_they_match_the_requested_keys() {
    for residue in [
        vec![1, 114, 17, 80, 2, 114],
        vec![1, 66, 2, 66],
        vec![1, 66, 2, 66, 8],
        vec![1, 114, 17, 81, 2, 114],
    ] {
        let root = temp();
        let dir = root.join("affectations");
        let dev = RefCell::new(Fake {
            no_other: true,
            residue: Some(residue.clone()),
            ..Default::default()
        });
        let s = keyboard(&dev);
        let before = s.inspect(TARGET, &dir).unwrap();
        assert!(
            s.install_macro(before, &single_key(), &dir, &|| false)
                .is_err()
        );
        assert_eq!(dev.borrow().writes, 1);
        assert_eq!(dev.borrow().slots[0].as_ref(), Some(&residue));
        assert_eq!(s.inspect(TARGET, &dir).unwrap().action(), ORIGINAL);
        assert!(has_backup(before, &dir));
        assert!(
            s.restore_macro(s.inspect(TARGET, &dir).unwrap(), &dir, &|| false)
                .is_err()
        );
        assert_eq!(dev.borrow().deletes, 0);
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn reused_block_rejects_mismatched_data_charge_or_profile() {
    for change in 0..3 {
        let dir = temp();
        let dev = RefCell::new(Fake {
            keep: true,
            ..Default::default()
        });
        let s = keyboard(&dev);
        let start = s.inspect(TARGET, &dir).unwrap();
        let active = s.install_macro(start, &program(), &dir, &|| false).unwrap();
        let after = s.restore_macro(active, &dir, &|| false).unwrap();
        match change {
            0 => dev.borrow_mut().residue.as_mut().unwrap()[91] ^= 1,
            1 => dev.borrow_mut().bad_charge = true,
            _ => dev.borrow_mut().guid = 7,
        }
        let writes = dev.borrow().writes;
        assert!(
            s.install_macro(after, &single_key(), &dir, &|| false)
                .is_err()
        );
        assert_eq!(dev.borrow().writes, writes + 1);
        assert_eq!(dev.borrow().deletes, 1);
        assert_eq!(s.inspect(TARGET, &dir).unwrap().action(), ORIGINAL);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn recycled_partial_transfer_needs_proof_of_each_remaining_chunk() {
    for changed in [false, true] {
        let dir = temp();
        let dev = RefCell::new(Fake {
            keep: true,
            ..Default::default()
        });
        let s = keyboard(&dev);
        let start = s.inspect(TARGET, &dir).unwrap();
        let active = s.install_macro(start, &program(), &dir, &|| false).unwrap();
        let after = s.restore_macro(active, &dir, &|| false).unwrap();
        // Stop after the first packet of a shorter replacement.
        let stop = dev.borrow().writes + 2;
        assert!(
            s.install_macro(after, &single_key(), &dir, &|| dev.borrow().writes >= stop)
                .is_err()
        );
        assert!(has_backup(after, &dir));
        if changed {
            dev.borrow_mut().slots[0].as_mut().unwrap()[90] ^= 1;
        }
        let outcome = s.restore_macro(s.inspect(TARGET, &dir).unwrap(), &dir, &|| false);
        assert_eq!(outcome.is_err(), changed);
        assert_eq!(dev.borrow().deletes, if changed { 1 } else { 2 });
        assert_eq!(has_backup(after, &dir), changed);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn refuse_a_dangling_or_shared_macro_on_either_layer() {
    for layer in [0, 1] {
        let dir = temp();
        let dev = RefCell::new(Fake::default());
        let s = keyboard(&dev);
        let reference = Some((117, layer, Action([4, 3, 0, 2, 1, 0, 0])));
        dev.borrow_mut().reference = reference;
        let start = s.inspect(TARGET, &dir).unwrap();
        assert!(s.install_macro(start, &program(), &dir, &|| false).is_err());
        assert_eq!(dev.borrow().writes, 0);
        dev.borrow_mut().reference = None;
        let active = s.install_macro(start, &program(), &dir, &|| false).unwrap();
        dev.borrow_mut().reference = reference;
        assert!(s.restore_macro(active, &dir, &|| false).is_err());
        assert_eq!(dev.borrow().deletes, 0);
        assert!(has_backup(active, &dir));
        dev.borrow_mut().reference = None;
        s.restore_macro(s.inspect(TARGET, &dir).unwrap(), &dir, &|| false)
            .unwrap();
        assert_eq!(dev.borrow().deletes, 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
