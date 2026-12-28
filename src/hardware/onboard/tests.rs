use super::*;
use std::{
    cell::Cell,
    time::{SystemTime, UNIX_EPOCH},
};

const RADIO_BUTTON: Target = Target {
    device: Device::Mouse,
    id: 4,
    shifted: false,
};

// Only backup persistence is real. Never point change() at the working
// directory, even when testing a command that should fail its preflight.
struct RadioBackups(std::path::PathBuf);

impl RadioBackups {
    fn new() -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "rustsynapse-radio204-{}-{now}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for RadioBackups {
    fn drop(&mut self) {
        if let Ok(files) = fs::read_dir(&self.0) {
            for file in files.flatten() {
                let _ = fs::remove_file(file.path());
            }
        }
        let _ = fs::remove_dir(&self.0);
    }
}

fn receiver_204(
    mapping: impl Fn(&Packet) -> Vec<u8>,
) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String>> {
    Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: move |p: &Packet| {
            Ok(match (p[6], p[7], p[8]) {
                (2, 0, 0x81) => vec![2, 4],
                (2, 0, 0x84) => vec![0, 0],
                (22, 0, 0x82) => b"MOCK204ONLY".to_vec(),
                (1, 5, 0x84) => vec![1],
                (10, 2, 0x8c | 0x0c) => {
                    assert_eq!(p[9..11], [1, RADIO_BUTTON.id]);
                    assert!(p[11] <= 1);
                    mapping(p)
                }
                _ => panic!("unexpected command on the mock receiver"),
            })
        },
    }
}

#[test]
fn receiver_204_requires_two_identical_replies_per_requested_layer() {
    let backups = RadioBackups::new();
    for echo in [0, 1] {
        for changed in 0..4 {
            for byte in [2, 5] {
                let reads = Cell::new(0);
                let s = receiver_204(|p| {
                    assert_eq!(p[8], 0x8c, "a varying reply must prevent every SET");
                    let i = reads.get();
                    assert_eq!(p[11], [0, 1, 1, 0][i % 4]);
                    reads.set(i + 1);
                    let mut data = vec![1, 4, echo, 1, 1, 4 + p[11], 0, 0, 0, 0];
                    // The initial inspection is consistent. During change's
                    // preflight flip one action or echo in the next quartet.
                    if i == 4 + changed {
                        data[byte] ^= 1;
                    }
                    data
                });
                let before = s.inspect(RADIO_BUTTON, &backups.0).unwrap();
                assert!(before.writable() && before.layers_verified());
                assert_eq!(before.action(), action("Précédent (souris)"));
                assert_eq!(before.sibling(), action("Suivant (souris)"));
                assert_eq!(reads.get(), 4);
                let why = s
                    .change(before, action("F23"), &backups.0, || false)
                    .unwrap_err();
                assert!(why.contains("instable"), "{why}");
            }
        }
    }
    assert_eq!(fs::read_dir(&backups.0).unwrap().count(), 0);
}

#[test]
fn receiver_204_rejects_reversed_invalid_and_truncated_headers() {
    for case in 0..5 {
        let s = receiver_204(|p| {
            assert_eq!(p[8], 0x8c);
            let mut data = vec![1, 4, 0, 1, 1, 4, 0, 0, 0, 0];
            match case {
                0 => data[2] = 1 - p[11],
                1 => data[2] = 2,
                2 => data[0] = 2,
                3 => data[1] = 5,
                _ => data.truncate(9),
            }
            data
        });
        assert!(s.inspect(RADIO_BUTTON, Path::new(".")).is_err());
    }
}

#[test]
fn receiver_204_restores_f23_on_either_layer_after_constant_echo() {
    for echo in [0, 1] {
        for shifted in [false, true] {
            let target = Target {
                shifted,
                ..RADIO_BUTTON
            };
            let layer = usize::from(shifted);
            let initial = [action("Précédent (souris)"), action("F8")];
            let layers = Cell::new(initial);
            let last_written = Cell::new(echo);
            let reads = Cell::new(0);
            let writes = Cell::new(0);
            let backups = RadioBackups::new();
            let dir = backups.0.as_path();
            let s = receiver_204(|p| {
                if p[8] == 0x8c {
                    let i = reads.get();
                    assert_eq!(p[11], [0, 1, 1, 0][i % 4]);
                    reads.set(i + 1);
                    let mut data = vec![1, 4, last_written.get()];
                    data.extend(layers.get()[usize::from(p[11])].0);
                    return data;
                }
                assert_eq!(p[9..12], target.header(1));
                assert!(fs::read_dir(dir).unwrap().count() >= 4);
                assert_eq!(reads.get(), [12, 28][writes.get()]);
                let expected = [action("F23"), initial[layer]][writes.get()];
                assert_eq!(p[12..19], expected.0);
                let mut next = layers.get();
                next[layer] = expected;
                layers.set(next);
                last_written.set(p[11]);
                writes.set(writes.get() + 1);
                vec![]
            });
            let before = s.inspect(target, dir).unwrap();
            assert_eq!(reads.get(), 4);
            assert_eq!(before.original(), None);
            assert_eq!(before.action(), initial[layer]);
            assert_eq!(before.sibling(), initial[1 - layer]);
            assert!(before.writable() && before.layers_verified());

            let changed = s.change(before, action("F23"), dir, || false).unwrap();
            assert_eq!(writes.get(), 1);
            assert_eq!(changed.action(), action("F23"));
            assert_eq!(changed.sibling(), initial[1 - layer]);
            assert_eq!(changed.original(), Some(initial[layer]));
            assert!(changed.writable() && changed.layers_verified());
            let other = s.inspect(changed.opposite().target, dir).unwrap();
            assert_eq!(other.original(), Some(initial[1 - layer]));
            assert_eq!(other.action(), initial[1 - layer]);
            assert_eq!(other.sibling(), action("F23"));

            let restored = s
                .change(changed, changed.original().unwrap(), dir, || false)
                .unwrap();
            assert_eq!(writes.get(), 2);
            assert_eq!(layers.get(), initial);
            assert_eq!(restored.record, before.record);
            assert_eq!(restored.sibling(), before.sibling());
            assert_eq!(restored.original(), Some(initial[layer]));
            assert!(restored.layers_verified());
            assert_eq!(reads.get(), 32);
        }
    }
}

#[test]
fn ambiguous_layer_is_read_only() {
    let t = Target {
        device: Device::Mouse,
        id: 4,
        shifted: false,
    };
    let s = Session {
        device: t.device,
        pid: 0x007d,
        exchange: |p: &Packet| {
            Ok(match (p[7], p[8]) {
                (2, 0x8c) => vec![1, 4, 1, 1, 1, 4, 0, 0, 0, 0],
                (5, 0x84) => vec![1],
                (0, 0x81) => vec![1, 0],
                (0, 0x82) => b"MOCK1234".to_vec(),
                _ => panic!("unexpected command"),
            })
        },
    };
    for shifted in [false, true] {
        let v = s.inspect(Target { shifted, ..t }, Path::new(".")).unwrap();
        assert!(!v.writable());
        assert!(!v.layers_verified());
        assert!(s.change(v, ACTIONS[1].1, Path::new("."), || false).is_err());
    }
}

#[test]
fn huntsman_checks_both_views_and_preserves_a_special_second_layer() {
    let t = Target {
        device: Device::Keyboard,
        id: 17,
        shifted: false,
    };
    let disagree = Cell::new(false);
    let keyboard = Session {
        device: Device::Keyboard,
        pid: 0x02a6,
        exchange: |p: &Packet| {
            Ok(match (p[7], p[8]) {
                (5, 0x84) => vec![1],
                (0, 0x82) => b"MOCK1234".to_vec(),
                (2, 0x8d | 0x9e) => {
                    let mut answer = p[9..12].to_vec();
                    match (p[10], p[11]) {
                        (119, 1) => answer.extend([17, 1, 5]),
                        (119, 0) => answer.extend([2, 2, 0, 65]),
                        (112, 0) => answer.extend([2, 2, 0, 58]),
                        (17, _) => answer.extend([
                            2,
                            2,
                            0,
                            if disagree.get() && p[8] == 0x8d {
                                26
                            } else {
                                20
                            },
                        ]),
                        _ => panic!("unexpected target"),
                    };
                    if p[8] == 0x9e {
                        answer.resize(10, 0);
                    }
                    answer
                }
                _ => panic!("unexpected write"),
            })
        },
    };
    let dir = Path::new(".");
    let a = keyboard.inspect(t, dir).unwrap();
    assert!(a.writable());
    assert_eq!(a.action().description(), "A");
    let f8 = keyboard.inspect(Target { id: 119, ..t }, dir).unwrap();
    assert!(!f8.writable());
    assert!(f8.layers_verified());
    assert!(keyboard.inspect(Target { id: 200, ..t }, dir).is_err());
    disagree.set(true);
    assert!(!keyboard.inspect(t, dir).unwrap().writable());
}

fn action(label: &str) -> Action {
    ACTIONS.iter().find(|row| row.0 == label).unwrap().1
}

#[test]
fn firmware_ids_differ_from_azerty_usages_and_never_target_reserved_inputs() {
    assert_eq!(sources(Device::Keyboard).len(), 85);
    assert_eq!(sources(Device::Mouse).len(), 8);
    for device in Device::ALL {
        let rows = sources(device);
        for (i, (id, _)) in rows.iter().enumerate() {
            assert!(!rows[..i].iter().any(|e| e.0 == *id));
        }
    }
    for (row, col, id, key, usage) in [
        (2, 2, 17, "A", 20),
        (2, 3, 18, "Z", 26),
        (3, 11, 40, "M", 51),
        (4, 5, 48, "C", 6),
        (0, 10, 119, "F8", 65),
    ] {
        assert_eq!(keyboard_id(row * 22 + col), Some(id));
        let t = Target {
            device: Device::Keyboard,
            id,
            shifted: false,
        };
        assert_eq!(t.label(), key);
        let wire = request_write(t, 1, 7, action(key)).unwrap();
        assert_eq!(&wire[6..16], &[10, 2, 0x0d, 1, id, 0, 2, 2, 0, usage]);
    }
    for shifted in [false, true] {
        for id in [
            15, 16, 30, 43, 44, 57, 58, 59, 60, 61, 62, 63, 64, 76, 90, 110, 120, 121, 122, 123,
            126, 127, 129,
        ] {
            let t = Target {
                device: Device::Keyboard,
                id,
                shifted,
            };
            assert!(request_read(t, 1, 7).is_err());
            assert!(request_write(t, 1, 7, action("Désactivé")).is_err());
        }
        for id in [0, 1, 2, 6, 7, 8, 13, 15] {
            assert!(
                request_write(
                    Target {
                        device: Device::Mouse,
                        id,
                        shifted
                    },
                    1,
                    2,
                    action("Désactivé")
                )
                .is_err()
            );
        }
    }
}

#[test]
fn only_restorable_and_supported_actions_reach_the_encoder() {
    let t = Target {
        device: Device::Mouse,
        id: 11,
        shifted: false,
    };
    for slot in [0, 6, 255] {
        assert!(request_read(t, slot, 1).is_err());
    }
    assert!(request_write(Target { shifted: true, ..t }, 1, 1, action("Hypershift")).is_err());
    assert!(request_write(Target { id: 9, ..t }, 1, 1, action("Hypershift")).is_err());
    assert!(
        request_write(
            Target {
                id: 112,
                device: Device::Keyboard,
                ..t
            },
            1,
            1,
            action("Palier DPI +")
        )
        .is_err()
    );
    assert!(Action::dpi_clutch(99, 800).is_err());
    assert!(Action::dpi_clutch(125, 900).is_err());
    assert!(Action::dpi_clutch(100, 20_050).is_err());
    assert!(Action::profile(0).is_err());
    assert!(Action::profile(6).is_err());
    assert!(action("C").turbo(0).is_err());
    assert!(action("Z").turbo(51).is_err());
    assert!(action("Z").modifiers(8).is_err());
    assert!(action("F4").modifiers(4).is_err());
    assert!(action("Suppr.").modifiers(5).is_err());
    for (label, a) in ACTIONS {
        assert_eq!(a.label(), *label);
        let packet = request_write(t, 2, 0x1f, *a).unwrap();
        assert_eq!(Action::parse(&packet[9..19], t.header(2)).unwrap(), *a);
        let saved = serde_json::to_string(a).unwrap();
        assert_eq!(serde_json::from_str::<Action>(&saved).unwrap(), *a);
    }
}

#[test]
fn legacy_backups_and_full_width_fields_are_decoded_losslessly() {
    let old = r#"{"target":{"device":"Mouse","id":4,"shifted":false},"identity":123,"slot":1,"action":[1,1,4,0]}"#;
    let r: Record = serde_json::from_str(old).unwrap();
    assert_eq!(r.action.label(), "Précédent (souris)");
    assert_eq!(serde_json::to_string(&r).unwrap(), old);
    for invalid in ["[]", "[1]", "[1,3,4,0]", "[0,0,0,1]", "[1,6,1,2,3,4,5]"] {
        assert!(serde_json::from_str::<Action>(invalid).is_err());
    }
    let h = [3, 11, 0];
    assert!(Action::parse(&[3, 11, 0, 1, 1, 4, 0, 1], h).is_err());
    for data in [
        &[3u8, 11, 1, 2, 2, 0, 58][..],
        &[3, 12, 0, 2, 2, 0, 58],
        &[2, 11, 0, 2, 2, 0, 58],
        &[3, 11, 0, 2, 1, 0],
        &[3, 11, 0, 0, 1, 8],
    ] {
        assert!(Action::parse(data, h).is_err());
    }
    assert_eq!(
        Action::parse(&[3, 11, 0, 2, 1, 0, 58], h).unwrap(),
        action("F1")
    );
    assert_eq!(
        Action::parse(&[3, 11, 0, 0, 1, 0], h).unwrap(),
        action("Désactivé")
    );
    let t = Target {
        device: Device::Mouse,
        id: 11,
        shifted: false,
    };
    assert!(
        !Action::parse(&[3, 11, 0, 3, 3, 0, 2, 1], h)
            .unwrap()
            .allowed(t)
    );
    for (a, expected) in [
        (
            Action::dpi_clutch(800, 1250).unwrap(),
            [6, 5, 5, 3, 32, 4, 226],
        ),
        (action("Z").turbo(7).unwrap(), [13, 4, 0, 26, 0, 142, 0]),
        (
            action("Clic molette").turbo(3).unwrap(),
            [14, 3, 3, 1, 77, 0, 0],
        ),
    ] {
        let mut p = request_write(t, 3, 7, a).unwrap();
        assert_eq!(p[12..19], expected);
        p[13] = 1;
        assert_eq!(Action::parse(&p[9..19], h).unwrap(), a);
        let saved = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<Action>(&saved).unwrap(), a);
    }
}

#[test]
fn profile_target_requires_a_unique_list_including_active_and_destination() {
    for (payload, expected) in [
        (vec![3, 1, 2, 5], true),
        (vec![2, 2, 5], false),
        (vec![1, 1], false),
        (vec![3, 1, 5, 5], false),
        (vec![3, 1, 5], false),
        (vec![2, 1, 6], false),
    ] {
        let s = Session {
            device: Device::Mouse,
            pid: 0x007c,
            exchange: |p: &Packet| {
                assert_eq!(p[6..9], [80, 5, 0x81]);
                Ok(payload.clone())
            },
        };
        assert_eq!(s.verify_destination(1, 5).is_ok(), expected);
    }
}

#[test]
fn writes_require_fresh_layers_and_durable_backups_then_verify_rollback() {
    for (device, pid, id, shifted, cmd, old, new) in [
        (
            Device::Mouse,
            0x007c,
            4,
            false,
            0x0c,
            action("Précédent (souris)"),
            action("Hypershift"),
        ),
        (
            Device::Keyboard,
            0x0292,
            119,
            true,
            0x0d,
            action("F8"),
            action("F13"),
        ),
        (
            Device::Mouse,
            0x007c,
            11,
            true,
            0x0c,
            action("Désactivé"),
            Action::dpi_clutch(800, 1200).unwrap(),
        ),
    ] {
        let t = Target {
            device,
            id,
            shifted,
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "rustsynapse-bindings-{}-{now}-{id}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let sibling = Cell::new(action("F8"));
        let current = Cell::new(old);
        let slot = Cell::new(1u8);
        let writes = Cell::new(0);
        let s = Session {
            device,
            pid,
            exchange: |p: &Packet| {
                Ok(match (p[7], p[8]) {
                    (5, 0x84) => vec![slot.get()],
                    (0, 0x82) => b"MOCK1234".to_vec(),
                    (2, read) if read == (cmd | 0x80) => {
                        assert_eq!(p[6], 10);
                        assert_eq!(p[9..11], [slot.get(), id]);
                        let mut data = p[9..19].to_vec();
                        let a = if p[11] == shifted as u8 {
                            current.get()
                        } else {
                            sibling.get()
                        };
                        data[3..].copy_from_slice(&a.0);
                        data
                    }
                    (2, write) if write == cmd => {
                        assert_eq!(p[6], 10);
                        assert_eq!(p[9..12], t.header(1));
                        assert!(fs::read_dir(&dir).unwrap().count() >= 4);
                        writes.set(writes.get() + 1);
                        match writes.get() {
                            1 | 2 => current.set(Action(p[12..19].try_into().unwrap())),
                            3 => {}                         // ACK without a persisted change
                            4 => sibling.set(action("F2")), // wrong layer
                            _ => panic!("unexpected retry"),
                        }
                        vec![]
                    }
                    _ => panic!("unexpected command"),
                })
            },
        };
        let initial = s.inspect(t, &dir).unwrap();
        assert_eq!(initial.original(), None);
        slot.set(2);
        assert!(s.change(initial, new, &dir, || false).is_err());
        slot.set(1);
        sibling.set(action("F1"));
        assert!(s.change(initial, new, &dir, || false).is_err());
        sibling.set(action("F8"));
        assert!(s.change(initial, new, &dir, || true).is_err());
        assert_eq!(writes.get(), 0);
        let first = s.change(initial, new, &dir, || false).unwrap();
        assert_eq!(first.action(), new);
        assert_eq!(first.original(), Some(old));
        assert_eq!(first.sibling(), action("F8"));
        let second = s
            .inspect(
                Target {
                    shifted: !shifted,
                    ..t
                },
                &dir,
            )
            .unwrap();
        assert_eq!(second.original(), Some(action("F8")));
        let restored = s
            .change(first, first.original().unwrap(), &dir, || false)
            .unwrap();
        assert_eq!(restored.action(), old);
        assert_eq!(restored.original(), Some(old));
        assert!(s.change(restored, new, &dir, || false).is_err());
        assert!(
            s.change(restored, new, &dir, || false)
                .unwrap_err()
                .contains("autre couche")
        );
        sibling.set(action("F8"));
        fs::write(dir.join(initial.record.filename()), b"{}").unwrap();
        assert!(s.change(restored, new, &dir, || false).is_err());
        assert_eq!(writes.get(), 4);
        for file in fs::read_dir(&dir).unwrap() {
            fs::remove_file(file.unwrap().path()).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}

#[test]
fn wireless_keyboard_requires_an_observed_firmware_id_anchor() {
    let t = Target {
        device: Device::Keyboard,
        id: 40,
        shifted: true,
    };
    for usage in [112, 58] {
        let session = Session {
            device: Device::Keyboard,
            pid: 0x0290,
            exchange: |p: &Packet| {
                Ok(match (p[7], p[8]) {
                    (5, 0x84) => vec![1],
                    (0, 0x82) => b"MOCK1234".to_vec(),
                    (2, 0x8d) => {
                        let key = match p[10] {
                            112 => usage,
                            40 => 51,
                            _ => p[10],
                        };
                        vec![1, p[10], p[11], 2, 2, 0, key]
                    }
                    _ => panic!("unexpected request"),
                })
            },
        };
        assert_eq!(
            session.inspect(t, Path::new(".")).unwrap().writable(),
            usage == 58
        );
    }
}
