use super::*;
use std::cell::RefCell;

const BUTTON: Target = Target {
    device: Device::Mouse,
    id: 4,
    shifted: false,
};
const STOCK: Action = Action([1, 1, 4, 0, 0, 0, 0]);

#[derive(Default)]
struct Radio {
    keys: [Option<Action>; 2],
    slots: [Option<Vec<u8>>; 2],
    echo: u8,
    existing: Vec<u16>,
    references: Option<(u8, u8, u8, u8)>,
    extra_profile: bool,
    new_firmware: bool,
    fail_chunk: bool,
    wrong_recycle: bool,
    writes: usize,
    deletes: usize,
}

impl Radio {
    fn exchange(&mut self, p: &Packet) -> Result<Vec<u8>, String> {
        let args = &p[9..9 + usize::from(p[6])];
        let occupied = self.slots.iter().flatten().count();
        let count = self.existing.len() + occupied;
        let slot = || usize::from(args[1] - 1);
        if p[8] < 128 {
            self.writes += 1
        }
        Ok(match (p[7], p[8]) {
            (0, 0x81) => vec![2, if self.new_firmware { 5 } else { 4 }],
            (0, 0x84) => vec![0, 0],
            (0, 0x82) => b"MOCKRADIO".to_vec(),
            (5, 0x80) => vec![1 + u8::from(self.extra_profile)],
            (5, 0x8a) => vec![5],
            (5, 0x81) => {
                if self.extra_profile {
                    vec![5, 1, 2]
                } else {
                    vec![5, 1]
                }
            }
            (5, 0x84) => vec![1],
            (2, 0x84) => vec![10, 1, 2, 3, 4, 5, 11, 12, 14, 9, 10],
            (2, 0x8c) => {
                let mut row = vec![args[0], args[1], self.echo];
                let binding = match self.references {
                    Some((profile, id, shift, kind)) if [profile, id, shift] == args[..3] => {
                        Action([
                            kind,
                            if kind == 3 { 3 } else { 2 },
                            0,
                            1,
                            u8::from(kind == 3),
                            0,
                            0,
                        ])
                    }
                    _ if args[0] == 1 && (4..=5).contains(&args[1]) && args[2] == 0 => self.keys
                        [usize::from(args[1] - 4)]
                    .unwrap_or(Action([1, 1, args[1], 0, 0, 0, 0])),
                    _ => Action([1, 1, args[1], 0, 0, 0, 0]),
                };
                row.extend(binding.0);
                row
            }
            (2, 0x0c) => {
                let i = usize::from(args[1] - 4);
                let desired = Action::parse(args, [1, args[1], 0]).unwrap();
                assert!(
                    desired == Action([1, 1, args[1], 0, 0, 0, 0])
                        || desired.macro_id() == Some(1 + i as u8)
                );
                self.keys[i] = Some(desired);
                self.echo = args[2];
                vec![]
            }
            (6, 0x8e) => {
                let mut info = vec![0, 100, 0, 5, 224, 0, 0, 5, 196, 0, 0, 0, 28, 0];
                info[8] -= (occupied + self.deletes) as u8;
                if !self.wrong_recycle {
                    info[12] += self.deletes as u8;
                }
                info
            }
            (6, 0x80) => vec![0, count as u8],
            (6, 0x8b) => {
                assert_eq!(args.len(), 68);
                let mut page = vec![0, 0, 0, count as u8];
                for id in &self.existing {
                    page.extend(id.to_be_bytes())
                }
                for (i, s) in self.slots.iter().enumerate() {
                    if s.is_some() {
                        page.extend([0, 1 + i as u8])
                    }
                }
                page.resize(68, 0);
                page
            }
            (6, 8) => {
                assert!(self.slots[slot()].is_none());
                assert_eq!(args, [0, args[1], 0, 0, 0, 96]);
                self.slots[slot()] = Some(vec![255; 96]);
                vec![]
            }
            (6, 0x88) => {
                assert!(self.slots[slot()].is_some());
                vec![0, args[1], 0, 0, 0, 96]
            }
            (6, 0x89) => {
                let offset = usize::from(args[5]);
                assert_eq!(args.len(), 71);
                assert_eq!(args[..7], header(args[1], offset, 64));
                let mut reply = args[..7].to_vec();
                let data = self.slots[slot()].as_ref().unwrap();
                let n = 64.min(data.len() - offset);
                reply[6] = n as u8;
                reply.extend_from_slice(&data[offset..offset + n]);
                reply
            }
            (6, 9) => {
                let offset = usize::from(args[5]);
                let n = args.len() - 7;
                assert_eq!(n, if offset == 0 { 64 } else { 32 });
                assert_eq!(args[..7], header(args[1], offset, n));
                if self.fail_chunk && offset == 64 {
                    return Err("interrupted".to_string());
                }
                self.slots[slot()].as_mut().unwrap()[offset..offset + n]
                    .copy_from_slice(&args[7..]);
                vec![]
            }
            (6, 3) => {
                assert_eq!(args, [0, args[1]]);
                assert!(!self.existing.contains(&u16::from(args[1])));
                let initial = Action([1, 1, 3 + args[1], 0, 0, 0, 0]);
                assert_eq!(self.keys[slot()].unwrap_or(initial), initial);
                self.slots[slot()].take().unwrap();
                self.deletes += 1;
                vec![]
            }
            _ => panic!("unsupported command {:x?}", &p[7..9]),
        })
    }
}

fn temp() -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "rustsynapse-radio-{n}-{:?}",
        std::thread::current().id()
    ))
}

fn program() -> Vec<Step> {
    [Step::Key(63, true), Step::Delay(30), Step::Key(63, false)].repeat(16)
}

#[test]
fn radio_preserves_foreign_ids_and_checks_all_banks_before_deleting() {
    let dev = RefCell::new(Radio {
        echo: 1,
        existing: vec![0x1001, 33],
        extra_profile: true,
        ..Default::default()
    });
    let s = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |p: &Packet| dev.borrow_mut().exchange(p),
    };
    let dir = temp();
    let before = s.inspect(BUTTON, &dir).unwrap();
    assert!(before.writable());
    let original = s.macro_storage().unwrap();
    assert_eq!(original.ids, [33, 0x1001]);
    let active = s
        .install_macro(before, &program(), &dir, &|| false)
        .unwrap();
    assert_eq!(active.action().macro_id(), Some(1));
    assert!(has_backup(active, &dir));
    assert_eq!(s.macro_storage().unwrap().ids, [1, 33, 0x1001]);
    dev.borrow_mut().new_firmware = true;
    assert!(s.restore_macro(active, &dir, &|| false).is_err());
    dev.borrow_mut().new_firmware = false;
    for kind in [3, 4, 5, 15] {
        dev.borrow_mut().references = Some((2, 1, 1, kind));
        let current = s.inspect(BUTTON, &dir).unwrap();
        let err = s.restore_macro(current, &dir, &|| false).unwrap_err();
        assert!(err.contains("utilise encore"), "{err}");
        assert_eq!(dev.borrow().deletes, 0);
        assert!(has_backup(current, &dir));
    }
    dev.borrow_mut().references = None;
    let current = s.inspect(BUTTON, &dir).unwrap();
    let after = s.restore_macro(current, &dir, &|| false).unwrap();
    let restored = s.macro_storage().unwrap();
    assert_eq!(restored.ids, original.ids);
    assert_eq!(restored.free + 256, original.free);
    assert_eq!(restored.recyclable, original.recyclable + 256);
    assert_eq!(after.action(), STOCK);
    assert_eq!(after.sibling(), STOCK);
    assert_eq!(dev.borrow().deletes, 1);
    assert!(!has_backup(after, &dir));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn each_radio_macro_returns_its_page_in_either_order() {
    assert_eq!(
        [1, 255, 256, 257, 511, 512, 2048].map(release::pages),
        [256, 256, 256, 512, 512, 512, 2048]
    );
    for order in [[0, 1], [1, 0]] {
        let dev = RefCell::new(Radio::default());
        let s = Session {
            device: Device::Mouse,
            pid: 0x007d,
            exchange: |p: &Packet| dev.borrow_mut().exchange(p),
        };
        let dir = temp();
        let original = s.macro_storage().unwrap();
        let active = [4, 5].map(|id| {
            let before = s.inspect(Target { id, ..BUTTON }, &dir).unwrap();
            s.install_macro(before, &program(), &dir, &|| false)
                .unwrap()
        });
        for i in order {
            let after = s.restore_macro(active[i], &dir, &|| false).unwrap();
            assert!(!has_backup(after, &dir));
        }
        let final_state = s.macro_storage().unwrap();
        assert_eq!(final_state.ids, original.ids);
        assert_eq!(final_state.free + 512, original.free);
        assert_eq!(final_state.recyclable, original.recyclable + 512);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn interrupted_or_legacy_recovery_requires_exact_recycled_pages_and_never_deletes_twice() {
    for legacy in [true, false] {
        let dev = RefCell::new(Radio::default());
        let s = Session {
            device: Device::Mouse,
            pid: 0x007d,
            exchange: |p: &Packet| dev.borrow_mut().exchange(p),
        };
        let dir = temp();
        let before = s.inspect(BUTTON, &dir).unwrap();
        let active = s
            .install_macro(before, &program(), &dir, &|| false)
            .unwrap();
        dev.borrow_mut().wrong_recycle = true;
        assert!(s.restore_macro(active, &dir, &|| false).is_err());
        let after = s.inspect(BUTTON, &dir).unwrap();
        assert!(has_backup(after, &dir));
        if legacy {
            let saved = Journal::load(&dir, after.record).unwrap();
            fs::remove_file(saved.release_path(&dir)).unwrap();
        }
        let writes = dev.borrow().writes;
        assert!(s.restore_macro(after, &dir, &|| false).is_err());
        dev.borrow_mut().wrong_recycle = false;
        assert!(s.restore_macro(after, &dir, &|| false).is_ok());
        assert_eq!(dev.borrow().writes, writes);
        assert_eq!(dev.borrow().deletes, 1);
        assert!(!has_backup(after, &dir));
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn refuses_dangling_macro_and_recovers_partial_mouse_upload() {
    let dev = RefCell::new(Radio {
        references: Some((1, 2, 1, 4)),
        ..Default::default()
    });
    let s = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |p: &Packet| dev.borrow_mut().exchange(p),
    };
    let dir = temp();
    let before = s.inspect(BUTTON, &dir).unwrap();
    assert!(
        s.install_macro(before, &program(), &dir, &|| false)
            .is_err()
    );
    assert_eq!(dev.borrow().writes, 0);
    dev.borrow_mut().references = None;
    dev.borrow_mut().fail_chunk = true;
    let e = s
        .install_macro(before, &program(), &dir, &|| false)
        .unwrap_err();
    assert!(e.contains("restaurées et vérifiées"), "{e}");
    assert_eq!(dev.borrow().deletes, 1);
    assert!(!has_backup(before, &dir));
    assert_eq!(s.inspect(BUTTON, &dir).unwrap().action(), STOCK);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn receiver_rejects_other_firmware_and_keyboard_only_lengths() {
    let dev = RefCell::new(Radio {
        new_firmware: true,
        ..Default::default()
    });
    let mut s = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |p: &Packet| dev.borrow_mut().exchange(p),
    };
    assert!(s.macro_storage().is_err());
    s.pid = 0x007c;
    dev.borrow_mut().new_firmware = false;
    assert!(s.macro_storage().is_err());
    for steps in [
        vec![Step::Wheel(-1); 1025],
        vec![Step::Wheel(1), Step::Delay(65536)],
    ] {
        assert!(encode_for(Device::Keyboard, &steps).is_ok());
        assert!(encode_for(Device::Mouse, &steps).is_err());
    }
    assert_eq!(dev.borrow().writes, 0);
}
