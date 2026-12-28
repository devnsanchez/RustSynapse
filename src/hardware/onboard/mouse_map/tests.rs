use super::*;
use std::cell::Cell;

const BUTTONS: [u8; 11] = [10, 1, 2, 3, 4, 5, 11, 12, 14, 9, 10];

fn fake(
    pid: u16,
    alter: impl Fn(&Packet, &mut Vec<u8>),
) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String>> {
    Session {
        pid,
        device: Device::Mouse,
        exchange: move |p: &Packet| {
            let mut answer = match (p[7], p[8]) {
                (0, 0x81) => vec![1, 0],
                (0, 0x84) => vec![0, 0],
                (0, 0x82) => b"MOCK_PRIVATE_SERIAL".to_vec(),
                (5, 0x84) => vec![1],
                (2, 0x84) => BUTTONS.to_vec(),
                (2, 0x8c) => {
                    let id = p[10];
                    let layer = if pid == 0x007d { 1 } else { p[11] };
                    let (kind, action) = match id {
                        11 => (6, 1),
                        12 => (6, 2),
                        14 => (7, 4),
                        _ => (1, id),
                    };
                    vec![1, id, layer, kind, 1, action, 0, 0, 0, 0]
                }
                _ => panic!("only the documented GET commands are permitted"),
            };
            alter(p, &mut answer);
            Ok(answer)
        },
    }
}

#[test]
fn receiver_204_confirms_ten_buttons_in_forty_mapping_gets_with_either_constant_echo() {
    let mut previous = None;
    for echo in [0, 1] {
        let calls = Cell::new(0);
        let sample = fake(0x007d, |p, reply| match (p[7], p[8]) {
            (0, 0x81) => *reply = vec![2, 4],
            (0, 0x84) => *reply = vec![0, 0],
            (2, 0x8c) => {
                let i = calls.get();
                assert_eq!(p[6], 10);
                assert_eq!(p[9..12], [1, IDS[i / 4], [0, 1, 1, 0][i % 4]]);
                calls.set(i + 1);
                reply[2] = echo;
                if p[10] == 4 && p[11] == 1 {
                    reply[3..].copy_from_slice(&[2, 2, 0, 114, 0, 0, 0]); // F23
                }
            }
            _ => {}
        })
        .mouse_map_sample()
        .unwrap();
        assert_eq!(calls.get(), 40);
        assert!(
            sample
                .rows
                .iter()
                .all(|row| row.request_selected && row.layers.iter().all(|r| r.echo == echo))
        );
        let report = sample.compare(previous.take());
        assert_eq!(report.entries.len(), 10);
        assert_eq!(report.ambiguous, 0);
        assert_eq!(report.changed, 0, "an echo change alone is not a remap");
        assert!(report.entries.iter().all(|entry| entry.layers_verified));
        assert_eq!(report.entries[0].standard, "Clic gauche");
        assert_eq!(report.entries[1].shifted, "Clic droit");
        assert_eq!(report.entries[3].standard, "Précédent (souris)");
        assert_eq!(report.entries[3].shifted, "F23");
        assert_eq!(report.entries[9].standard, "Cycle profil +");
        previous = Some((1, report.sample));
    }
}

#[test]
fn receiver_204_discards_the_entire_inventory_if_one_last_button_read_varies() {
    for changed in 36..40 {
        let calls = Cell::new(0);
        let result = fake(0x007d, |p, reply| match (p[7], p[8]) {
            (0, 0x81) => *reply = vec![2, 4],
            (2, 0x8c) => {
                let i = calls.get();
                calls.set(i + 1);
                if i == changed {
                    assert_eq!(p[10], 14);
                    reply[5] ^= 1;
                }
            }
            _ => {}
        })
        .mouse_map_sample();
        assert!(matches!(result, Err(why) if why.contains("instable")));
    }
}

#[test]
fn receiver_204_in_another_mode_or_version_cannot_assume_a_constant_echo() {
    for (firmware, mode) in [([2, 4], [3, 0]), ([2, 4], [0, 1]), ([2, 5], [0, 0])] {
        let calls = Cell::new(0);
        let report = fake(0x007d, |p, reply| match (p[7], p[8]) {
            (0, 0x81) => *reply = firmware.to_vec(),
            (0, 0x84) => *reply = mode.to_vec(),
            (2, 0x8c) => calls.set(calls.get() + 1),
            _ => {}
        })
        .mouse_map_sample()
        .unwrap()
        .compare(None);
        assert_eq!(calls.get(), 20);
        assert_eq!(report.ambiguous, 10);
        assert!(report.entries.iter().all(|entry| !entry.layers_verified));
    }
}

fn temp() -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "rustsynapse-mouse-{stamp}-{:?}",
        std::thread::current().id()
    ))
}

#[test]
fn reads_all_buttons_and_preserves_wireless_ambiguity_and_click_protection() {
    let calls = Cell::new(0);
    let sample = fake(0x007d, |p, _| {
        if p[8] == 0x8c {
            calls.set(calls.get() + 1)
        }
    })
    .mouse_map_sample()
    .unwrap();
    let report = sample.compare(None);
    assert_eq!(calls.get(), 20);
    assert_eq!(report.entries.len(), 10);
    assert_eq!(report.ambiguous, 10);
    assert_eq!(report.changed, 0);
    assert!(!report.has_reference);
    assert_eq!(report.entries[0].standard, "Clic gauche");
    assert_eq!(report.entries[1].shifted, "Clic droit");
    assert_eq!(report.entries[3].shifted, "Précédent (souris)");
    assert_eq!(report.entries[9].standard, "Cycle profil +");
    for id in [1, 2] {
        assert!(
            Target {
                device: Device::Mouse,
                id,
                shifted: false
            }
            .check()
            .is_err()
        );
    }
}

#[test]
fn compares_same_mouse_and_profile_across_transports_without_replacing_history() {
    let dir = temp();
    let sample = fake(0x007d, |_, _| {}).mouse_map_sample().unwrap();
    let reference = sample.reference(&dir).unwrap();
    assert!(reference.is_none() && !dir.exists());
    let first = sample.compare(reference);
    let stable = save(&first, &dir).unwrap();
    assert!(stable.has_reference);
    assert_eq!(stable.changed, 0);
    let abandoned = stable.sample.folder(&dir).join("9999999999999.pending");
    fs::write(&abandoned, b"{").unwrap();
    assert!(stable.sample.reference(&dir).unwrap().is_some());
    fs::remove_file(abandoned).unwrap();
    assert!(save(&first, &dir).is_err());
    let cable = fake(0x007c, |p, reply| {
        if p[8] == 0x8c && p[10] == 4 && p[11] == 1 {
            reply[3..].copy_from_slice(&[2, 2, 0, 63, 0, 0, 0]);
        }
    })
    .mouse_map_sample()
    .unwrap();
    let old = cable.reference(&dir).unwrap();
    let latest = cable.compare(old);
    assert_eq!(latest.ambiguous, 0);
    assert_eq!(latest.changed, 1);
    assert_eq!(latest.entries[3].shifted, "F6");
    assert!(
        latest.entries[3]
            .previous
            .as_ref()
            .unwrap()
            .contains("Précédent")
    );
    let saved = save(&latest, &dir).unwrap();
    assert_eq!(saved.changed, 0);
    save(&saved, &dir).unwrap();
    assert_eq!(fs::read_dir(saved.sample.folder(&dir)).unwrap().count(), 2);
    let mut other = saved.sample.clone();
    other.identity += 1;
    assert!(other.reference(&dir).unwrap().is_none());
    other.identity -= 1;
    other.slot += 1;
    assert!(other.reference(&dir).unwrap().is_none());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn export_excludes_identifiers_unknown_bytes_history_and_mutable_ui_text() {
    let sample = fake(0x007d, |p, r| {
        if p[8] == 0x8c && p[10] == 4 {
            r[3..].copy_from_slice(&[186, 5, 222, 173, 190, 239, 125]);
        }
    })
    .mouse_map_sample()
    .unwrap();
    let id = sample.identity;
    let local = serde_json::to_string(&sample).unwrap();
    assert!(!local.contains("MOCK_PRIVATE_SERIAL"));
    let mut report = sample.compare(None);
    report.entries[3].label = "MOCK_PRIVATE_SERIAL".into();
    report.entries[3].previous = Some("old setting".into());
    let json = report.export_json().unwrap();
    let data: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(data["commandes"].as_array().unwrap().len(), 10);
    for text in [
        "MOCK_PRIVATE_SERIAL",
        "old setting",
        &id.to_string(),
        &format!("{id:016x}"),
        "identity",
        "222",
        "bytes",
    ] {
        assert!(!json.contains(text));
        assert!(!format!("{report:?}").contains(text));
    }
}

#[test]
fn rejects_partial_inventories_changed_identity_or_slot_and_unrelated_packets() {
    assert!(fake(0x0290, |_, _| panic!()).mouse_map_sample().is_err());
    for command in [0x82u8, 0x84, 0x8c] {
        let n = Cell::new(0);
        let sample = fake(0x007d, |p, reply| {
            if p[8] == command && p[7] != 2 {
                n.set(n.get() + 1);
                if n.get() == 2 {
                    reply[0] += 1;
                }
            } else if command == 0x8c && p[8] == command {
                reply[1] += 1;
            }
        })
        .mouse_map_sample();
        assert!(sample.is_err());
    }
    let missing = fake(0x007c, |p, r| {
        if p[7..9] == [2, 0x84] {
            r[1] = 2;
        }
    });
    assert!(missing.mouse_map_sample().is_err());
}
