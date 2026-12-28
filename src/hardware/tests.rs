use super::*;
use crate::{Advanced as A, Lighting};
use std::cell::{Cell, RefCell};
#[test]
fn feature_report_rejects_bad_sizes_corruption_and_stale_answers() {
    assert!(report(0, 81, 0, 0, &[]).is_err());
    assert!(report(0, 1, 0, 0, &[1, 2]).is_err());
    let req = report(3, 7, 4, 0x85, &[0]).unwrap();
    let mut reply = report(3, 7, 4, 0x85, &[0, 12, 128, 12, 128]).unwrap();
    reply[1] = 2;
    assert_eq!(reply[89], 134);
    assert_eq!(response_payload(&req, &reply), Ok(Some(&reply[9..16])));
    for i in [0, 1, 2, 4, 6, 7, 8, 10, 89] {
        let mut bad = reply;
        bad[i] ^= 0x80;
        assert!(response_payload(&req, &bad).is_err());
    }
    reply[1] = 1;
    assert_eq!(response_payload(&req, &reply), Ok(None));
    reply[1] = 3;
    assert!(response_payload(&req, &reply).is_err());
}

#[test]
fn real_mouse_payloads_are_decoded_without_writes() {
    let mouse = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |req: &Packet| {
            assert!(req[2] < 31);
            assert_eq!(req[89], checksum(req));
            Ok(match (req[7], req[8]) {
                (7, 0x80) => vec![0, 245],
                (7, 0x84) => vec![0, 1],
                (15, 0x84) => vec![1, 4, 84],
                (15, 0x82) => vec![0, 4, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                (4, 0x85) => vec![0, 12, 128, 12, 128, 0, 0],
                (0, 0x85) => vec![1],
                (_, cmd) if cmd >= 0x80 => return Err("optional read".into()),
                _ => panic!("unexpected command"),
            })
        },
    };
    let result = mouse.read();
    assert_eq!(result.battery, Some(96));
    assert_eq!(result.charging, Some(true));
    assert_eq!(result.dpi, Some(3200));
    assert_eq!(result.hz, Some(1000));
    assert_eq!(result.effect, Some(Effect::Spectrum));
    assert_eq!(result.rgb, None);
    assert_eq!(result.brightness, Some(33));
    assert!(result.warnings.is_empty());
}

#[test]
fn missing_fields_never_get_fabricated() {
    let keyboard = Session {
        device: Device::Keyboard,
        pid: 0x0290,
        exchange: |req: &Packet| {
            assert!((0x80..0x9f).contains(&req[2]));
            Ok(match (req[7], req[8]) {
                (7, 0x80) => vec![0, 255],
                (7, 0x84) => vec![0],
                (3, 0x80) => vec![1, 8, 1],
                (15, 0x84) => vec![1, 4, 127],        // wrong zone
                (15, 0x82) => vec![1, 5, 1, 0, 0, 1], // missing RGB bytes
                _ => panic!("unexpected command"),
            })
        },
    };
    let result = keyboard.read();
    assert_eq!(result.battery, Some(100));
    assert_eq!(result.charging, None);
    assert_eq!(result.brightness, None);
    assert_eq!(result.effect, None);
    assert_eq!(result.warnings.len(), 3);
}

#[test]
fn validate_all_groups_before_any_write() {
    let mouse = Session {
        device: Device::Mouse,
        pid: 0x007c,
        exchange: |req: &Packet| {
            Ok(match (req[7], req[8]) {
                (4, 0x85) => vec![0, 12, 128, 12, 128],
                (0, 0x85) => vec![8],
                (15, 0x82) => return Err("unavailable".into()),
                _ => panic!("unexpected command"),
            })
        },
    };
    for (dpi, hz) in [(0, 1000), (255, 1000), (20050, 1000), (800, 250)] {
        let invalid = Settings {
            dpi,
            hz,
            ..Settings::default()
        };
        assert!(mouse.apply(&invalid, false, true).is_err());
    }
    assert!(mouse.apply(&Settings::default(), true, true).is_err());
}

#[test]
fn performance_write_requires_matching_readback() {
    let dpi = RefCell::new(vec![0, 12, 128, 12, 128]);
    let rate = Cell::new(8);
    let writes = Cell::new(0);
    let fail = Cell::new(true);
    let mouse = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |req: &Packet| {
            match (req[7], req[8]) {
                (4, 0x85) => return Ok(dpi.borrow().clone()),
                (0, 0x85) => return Ok(vec![rate.get()]),
                (4, 5) => {
                    assert_eq!(&req[9..16], &[0, 6, 64, 6, 64, 0, 0]);
                    dpi.replace(req[9..16].to_vec());
                }
                (0, 5) => {
                    assert_eq!(req[9], 1);
                    if !fail.get() {
                        rate.set(req[9]);
                    }
                }
                _ => panic!("unexpected command"),
            }
            writes.set(writes.get() + 1);
            Ok(vec![])
        },
    };
    let settings = Settings {
        dpi: 1600,
        hz: 1000,
        ..Settings::default()
    };
    assert!(mouse.apply(&settings, false, true).is_err());
    assert_eq!(writes.get(), 2);
    fail.set(false);
    mouse.apply(&settings, false, true).unwrap();
    assert_eq!(writes.get(), 3); // the DPI was already acknowledged
    mouse.apply(&settings, false, true).unwrap();
    assert_eq!(writes.get(), 3);
}

#[test]
fn lighting_roundtrip_does_not_repeat_writes() {
    let state = RefCell::new(vec![1, 5, 3, 0, 0, 0]);
    let brightness = Cell::new(127);
    let writes = Cell::new(0);
    let keyboard = Session {
        device: Device::Keyboard,
        pid: 0x0292,
        exchange: |req: &Packet| {
            assert_eq!(req[7], 15);
            assert_eq!(&req[9..11], &[1, 5]);
            match req[8] {
                0x82 => return Ok(state.borrow().clone()),
                0x84 => return Ok(vec![1, 5, brightness.get()]),
                2 => {
                    state.replace(req[9..9 + usize::from(req[6])].to_vec());
                }
                4 => brightness.set(req[11]),
                _ => panic!("unexpected command"),
            }
            writes.set(writes.get() + 1);
            Ok(vec![])
        },
    };
    for (effect, brightness) in [
        (Effect::Static, 50),
        (Effect::Breathing, 99),
        (Effect::Off, 0),
        (Effect::Spectrum, 100),
        (Effect::Reactive(4), 100),
        (Effect::WaveLeft, 100),
        (Effect::WaveRight, 100),
        (
            Effect::Starlight {
                secondary: [200, 100, 0],
                speed: 1,
            },
            100,
        ),
    ] {
        let settings = Settings {
            lighting: Lighting {
                effect,
                rgb: [13, 61, 253],
                brightness,
            },
            ..Settings::default()
        };
        keyboard.apply(&settings, true, false).unwrap();
        let after = writes.get();
        keyboard.apply(&settings, true, false).unwrap();
        assert_eq!(writes.get(), after);
    }
    assert_eq!(writes.get(), 11);
    assert!(keyboard.apply(&Settings::default(), false, true).is_err());
}

#[test]
fn legacy_profiles_keep_linked_axes_and_opt_out_of_persistent_writes() {
    let old = r#"{"dpi":2500,"hz":500,"lighting":{"effect":"Spectrum","rgb":[80,90,120],"brightness":35}}"#;
    let mut settings: Settings = serde_json::from_str(old).unwrap();
    assert!(settings.valid());
    assert_eq!(settings.y(), 2500);
    assert!(!settings.advanced.selected.contains(&true));
    let mut reading = Reading {
        dpi: Some(800),
        dpi_y: Some(1600),
        ..Default::default()
    };
    reading.advanced.selected[A::IDLE] = true;
    reading.advanced.idle_seconds = 420;
    settings.import_performance(&reading);
    settings.import_advanced(&reading);
    assert_eq!(settings.advanced.idle_seconds, 420);
    assert!(!settings.advanced.selected.contains(&true));
    assert_eq!(
        encode_xy(settings.dpi, settings.y()).unwrap(),
        [0, 3, 32, 6, 64, 0, 0]
    );
    assert!(encode_xy(800, 20001).is_err());
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
}

#[test]
fn stages_preserve_z_and_refuse_changed_profile_or_bad_records() {
    let table = RefCell::new(vec![
        3, 1, 2, 1, 3, 32, 3, 32, 0x33, 0x44, 2, 6, 64, 6, 64, 0x55, 0x66,
    ]);
    let writes = Cell::new(0);
    let slot = Cell::new(3);
    let mouse = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |req: &Packet| match (req[7], req[8]) {
            (5, 0x84) => Ok(vec![slot.get()]),
            (4, 0x86) => {
                assert_eq!(req[6], 80);
                assert_eq!(req[9], slot.get());
                Ok(table.borrow().clone())
            }
            (4, 6) => {
                assert_eq!(req[6], 17);
                assert_eq!(
                    &req[9..26],
                    &[
                        3, 2, 2, 0, 3, 32, 3, 32, 0x33, 0x44, 1, 6, 64, 12, 128, 0x55, 0x66
                    ]
                );
                table.replace(req[9..26].to_vec());
                writes.set(writes.get() + 1);
                Ok(vec![])
            }
            (_, cmd) if cmd >= 0x80 => Err("other query".into()),
            _ => panic!("unexpected write"),
        },
    };
    let mut a = mouse.read_advanced();
    assert!(a.selected[A::STAGES]);
    a.stages.xy[1] = [1600, 3200];
    a.stages.active = 2;
    mouse.apply_advanced(&a).unwrap();
    mouse.apply_advanced(&a).unwrap();
    assert_eq!(writes.get(), 1);
    slot.set(4);
    assert!(mouse.apply_advanced(&a).is_err());
    slot.set(3);
    table.borrow_mut()[10] = 3;
    assert!(mouse.apply_advanced(&a).is_err());
    table.borrow_mut().truncate(9);
    assert!(mouse.apply_advanced(&a).is_err());
    assert_eq!(writes.get(), 1);
}

#[test]
fn idle_threshold_tracking_require_preflight_and_readback() {
    let idle = Cell::new(300u16);
    let low = Cell::new(39);
    let sensor = Cell::new([0, 4, 1, 1]);
    let calibrated = Cell::new(true);
    let mouse = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |req: &Packet| {
            match (req[7], req[8]) {
                (7, 0x83) => return Ok(idle.get().to_be_bytes().to_vec()),
                (7, 0x81) => return Ok(vec![low.get()]),
                (11, 0x83) => return Ok(vec![0, 4, u8::from(calibrated.get())]),
                (11, 0x8b) => return Ok(sensor.get().to_vec()),
                (7, 3) => idle.set(u16::from_be_bytes([req[9], req[10]])),
                (7, 1) => low.set(req[9]),
                (11, 11) => sensor.set(req[9..13].try_into().unwrap()),
                _ => panic!("unexpected command"),
            }
            Ok(vec![])
        },
    };
    let mut wanted = A {
        idle_seconds: 600,
        low_battery: 10,
        tracking: 6,
        ..Default::default()
    };
    assert!(mouse.apply_advanced(&wanted).is_err());
    for i in [A::IDLE, A::LOW, A::SENSOR] {
        wanted.selected[i] = true;
    }
    assert!(mouse.apply_advanced(&wanted).is_err());
    assert_eq!(idle.get(), 300);
    assert_eq!(low.get(), 39);
    calibrated.set(false);
    mouse.apply_advanced(&wanted).unwrap();
    assert_eq!(idle.get(), 600);
    assert_eq!(low.get(), 26);
    assert_eq!(sensor.get(), [0, 4, 2, 2]);
}

#[test]
fn wired_keyboard_game_and_sleep_verify_the_readback() {
    let game = Cell::new(false);
    let sleep = Cell::new(false);
    let keyboard = Session {
        device: Device::Keyboard,
        pid: 0x0292,
        exchange: |req: &Packet| {
            match (req[7], req[8]) {
                (3, 0x80) => return Ok(vec![1, 8, u8::from(game.get())]),
                (7, 0x88) => return Ok(vec![0, u8::from(sleep.get())]),
                (3, 0) => {
                    assert_eq!(&req[9..12], &[1, 8, 1]);
                    game.set(true);
                }
                (7, 8) => sleep.set(req[10] != 0),
                (7, 0x8b) => return Ok(vec![0, 1, 0, 60, 25]),
                (7, 11) => assert_eq!(&req[9..14], &[0, 1, 0, 60, 50]), // ignored by simulated firmware
                _ => panic!("unexpected command"),
            }
            Ok(vec![])
        },
    };
    let mut wanted = A {
        game: true,
        ..Default::default()
    };
    wanted.selected[A::GAME] = true;
    wanted.selected[A::SLEEP] = true;
    keyboard.apply_advanced(&wanted).unwrap();
    assert!(game.get() && sleep.get());
    wanted.selected[A::DIM] = true;
    assert!(keyboard.apply_advanced(&wanted).is_err());
}

#[test]
fn diagnostics_show_only_confirmed_observations() {
    let mut reading = Reading::default();
    reading.advanced.selected[A::GAME] = true;
    reading.advanced.game = true;
    let json = serde_json::json!(&reading);
    assert_eq!(json["advanced"], serde_json::json!({"game":true}));
    let mut settings = Settings::default();
    settings.advanced.idle_seconds = 720;
    settings.import_advanced(&reading);
    assert_eq!(settings.advanced.idle_seconds, 720);
    assert!(settings.advanced.game);
}

#[test]
fn lighting_manifest_distinguishes_wired_and_receiver_wave_axes() {
    for (pid, right, left) in [(0x0292, 2, 1), (0x0290, 1, 2), (0x02a6, 2, 1)] {
        for (effect, dir) in [(Effect::WaveLeft, left), (Effect::WaveRight, right)] {
            let payload = vec![1, 5, 4, dir, 40, 0];
            assert_eq!(
                effect_args_for_pid(pid, effect, [1, 2, 3]).unwrap(),
                payload
            );
            let session = Session {
                device: Device::Keyboard,
                pid,
                exchange: |_: &Packet| Ok(payload.clone()),
            };
            assert_eq!(session.effect().unwrap(), (Some(effect), None));
        }
    }
    for pid in [0x007c, 0x007d] {
        assert_eq!(
            effect_args_for_pid(pid, Effect::Reactive(4), [5, 6, 7]).unwrap(),
            vec![1, 4, 5, 0, 4, 1, 5, 6, 7]
        );
    }
    let effect = Effect::Starlight {
        speed: 3,
        secondary: [28, 2, 251],
    };
    assert_eq!(
        effect_args_for_pid(0x0290, effect, [7, 4, 173]).unwrap(),
        vec![1, 5, 7, 2, 3, 2, 7, 4, 173, 28, 2, 251]
    );
}

#[test]
fn huntsman_never_sends_power_or_sleep_commands() {
    let game = Cell::new(0);
    let keyboard = Session {
        device: Device::Keyboard,
        pid: 0x02a6,
        exchange: |req: &Packet| {
            Ok(match (req[7], req[8]) {
                (3, 0x80) => vec![1, 8, game.get()],
                (3, 0x00) => {
                    assert_eq!(&req[9..12], &[1, 8, 1]);
                    game.set(1);
                    vec![]
                }
                (15, 0x84) => vec![1, 5, 255],
                (15, 0x82) => vec![0, 5, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                _ => panic!("unexpected command"),
            })
        },
    };
    let observed = keyboard.read();
    assert!(observed.warnings.is_empty());
    assert_eq!(observed.effect, Some(Effect::Spectrum));
    assert_eq!(observed.brightness, Some(100));
    assert_eq!(observed.battery, None);
    assert!(Device::Keyboard.wired(observed.pid));
    let mut desired = observed.advanced;
    desired.game = true;
    desired.selected[A::SLEEP] = true;
    assert!(keyboard.apply_advanced(&desired).is_err());
    assert_eq!(game.get(), 0);
    desired.selected[A::SLEEP] = false;
    keyboard.apply_advanced(&desired).unwrap();
    assert_eq!(game.get(), 1);
}

#[test]
fn unsupported_effects_fail_before_any_hid_exchange() {
    let mouse = Session {
        device: Device::Mouse,
        pid: 0x007d,
        exchange: |_: &Packet| -> Result<Vec<u8>, String> { panic!("no exchange expected") },
    };
    for effect in [
        Effect::WaveLeft,
        Effect::WaveRight,
        Effect::Starlight {
            speed: 1,
            secondary: [44; 3],
        },
        Effect::Reactive(0),
        Effect::Reactive(5),
    ] {
        let mut settings = Settings::default();
        settings.lighting.effect = effect;
        assert!(!settings.valid_for(Device::Mouse));
        assert!(mouse.apply(&settings, true, true).is_err());
        assert!(effect_args_for_pid(0x007d, effect, [1; 3]).is_err());
    }
    let mut invalid = Settings::default();
    invalid.lighting.effect = Effect::Starlight {
        speed: 4,
        secondary: [100; 3],
    };
    assert!(!invalid.valid_for(Device::Keyboard));
}

#[test]
fn truncated_dual_color_is_not_imported_as_a_known_effect() {
    let keyboard = Session {
        device: Device::Keyboard,
        pid: 0x0292,
        exchange: |_: &Packet| Ok(vec![1, 5, 7, 2, 1, 2, 90, 120, 67, 0, 0]),
    };
    assert!(keyboard.effect().is_err());
}

#[test]
fn profiles_keep_speed_secondary_color_and_direction() {
    for effect in [
        Effect::Starlight {
            secondary: [200, 68, 31],
            speed: 3,
        },
        Effect::WaveRight,
        Effect::WaveLeft,
        Effect::Reactive(4),
    ] {
        let s = Settings {
            lighting: Lighting {
                effect,
                brightness: 45,
                rgb: [77, 11, 45],
            },
            ..Settings::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        let restored: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, s);
        assert!(restored.valid_for(Device::Keyboard));
        assert_eq!(
            restored.valid_for(Device::Mouse),
            matches!(effect, Effect::Reactive(_))
        );
    }
    assert_eq!(
        effect_args(Device::Mouse, Effect::Static, [1, 2, 3]),
        vec![1, 4, 1, 0, 0, 1, 1, 2, 3]
    );
}
