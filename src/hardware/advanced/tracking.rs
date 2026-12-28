//! DeathAdder V2 Pro Smart Tracking, based on OpenSynapse 52220e76
//! RazerProximitySensorProtocol, RazerCalibrationCatalogData (Smart0) and
//! RazerSurfaceCalibrationClient.Configuration. We only change an already
//! adjustable lift setting. Never toggle calibration, enter sampling mode,
//! or attempt to rewrite the 007D 2.04 initial [0,0] pair rejected in use.
use super::*;
use serde_json::{Value, json};

const INITIAL: &str = "Mode initial · distance non indiquée. Lecture seule car le récepteur refuse de rétablir ce mode.";

pub(super) fn parameters(code: u8) -> Result<[u8; 4], String> {
    match code {
        1..=3 => Ok([0, 4, 1, code - 1]),
        4..=6 => Ok([0, 4, 2, code - 4]),
        _ => Err("Distance de suivi incorrecte.".into()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tracking {
    Initial,
    Adjustable(u8),
    Surface(&'static str),
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn observed_tracking(&self) -> Result<Tracking, String> {
        if self.device != Device::Mouse || !matches!(self.pid, 0x007c | 0x007d) {
            return Err("Capteur non pris en charge.".into());
        }
        let status = self.get(11, 0x83, 3, &[0, 4], 3)?;
        let lift = self.get(11, 0x8b, 4, &[0, 4], 4)?;
        match (status.as_slice(), lift.as_slice()) {
            ([0, 4, 0], [0, 4, 0, 0]) if self.wireless_protocol() => Ok(Tracking::Initial),
            ([0, 4, 0], [0, 4, mode @ 1..=2, level @ 0..=2]) => {
                Ok(Tracking::Adjustable((*mode - 1) * 3 + *level + 1))
            }
            ([0, 4, 1], [0, 4, 3 | 4, _]) => Ok(Tracking::Surface(
                "Calibrage de tapis actif · profil prédéfini protégé.",
            )),
            ([0, 4, 1], [0, 4, 5 | 6, _]) => Ok(Tracking::Surface(
                "Calibrage manuel actif · profil de tapis protégé.",
            )),
            ([0, 4, 1], [0, 4, _, _]) => Ok(Tracking::Surface(
                "Calibrage de surface actif · lecture seule.",
            )),
            _ => Err("Mode du capteur non reconnu · lecture seule.".into()),
        }
    }

    pub(super) fn read_tracking(&self) -> Result<u8, String> {
        match self.observed_tracking()? {
            Tracking::Initial => Err(INITIAL.into()),
            Tracking::Adjustable(code) => Ok(code),
            Tracking::Surface(reason) => Err(reason.into()),
        }
    }

    pub(super) fn prepare_tracking_change(&self, expected: u8) -> Result<(), String> {
        if self.read_tracking()? != expected {
            return Err(
                "Le suivi du capteur a changé. Actualise les réglages de la souris.".into(),
            );
        }
        Ok(())
    }

    fn inspect_tracking(&self) -> Result<Value, String> {
        let state = self.observed_tracking()?;
        if self.observed_tracking()? != state {
            return Err("Le capteur a changé pendant le relevé.".into());
        }
        let source = format!("1532:{:04X}", self.pid);
        Ok(match state {
            Tracking::Initial => {
                json!({"source":source,"inspected":true,"editable":false,"mode":"initial","lift_register":[0,0],"distance_mm":null,"reason":INITIAL})
            }
            Tracking::Surface(reason) => {
                json!({"source":source,"inspected":true,"editable":false,"mode":"surface","reason":reason})
            }
            Tracking::Adjustable(code) => {
                let [_, _, mode, height] = parameters(code)?;
                let (lift, landing) = match code {
                    4 => (2, 1),
                    5 => (3, 1),
                    6 => (3, 2),
                    n => (n, n),
                };
                json!({"source":source,"inspected":true,"editable":true,"mode":if mode==1{"common"}else{"asymmetric"},
                    "tracking":code,"lift_register":[mode,height],"lift_mm":lift,"landing_mm":landing})
            }
        })
    }

    // RazerProximitySensorProtocol sends [class id, sensor id] for 0B:xx.
    // Compare 00/04 with the alternate class 01/04 by GET only. Never infer
    // that the first byte selects persistent storage or the active bank.
    fn sensor_registers(&self, class: u8) -> Value {
        let mut fields = json!({"selector":[class,4]});
        for (name, cmd, size) in [
            ("state", 0x83, 3),
            ("lift", 0x8b, 4),
            ("configuration", 0x85, 10),
            ("lift_to_track", 0x8c, 18),
            ("track_to_lift", 0x8d, 18),
        ] {
            let selector = [class, 4];
            fields[name] = match self.get(11, cmd, size, &selector, 0) {
                Ok(data) => json!({"payload":data,
                    "valid":data.len()==usize::from(size) && data.starts_with(&selector)}),
                Err(reason) => json!({"error":reason,"valid":false}),
            };
        }
        fields
    }

    fn detailed_tracking(&self) -> Result<Value, String> {
        let mut report = self.inspect_tracking()?;
        if !self.wireless_protocol() {
            return Ok(report);
        }
        let identity = self
            .mapping_identity()
            .ok_or("Identité du récepteur non confirmée.")?;
        let slot = self.mapping_slot()?;
        let mut ids = self.get(5, 0x81, 80, &[], 2)?;
        let count = self.get(5, 0x80, 1, &[], 1)?;
        if count.len() != 1
            || !(1..=5).contains(&count[0])
            || ids.len() != usize::from(count[0]) + 1
            || ids[0] != 5
        {
            return Err("Liste des mémoires non confirmée.".into());
        }
        ids.remove(0);
        ids.sort_unstable();
        if !ids.contains(&slot)
            || ids.windows(2).any(|p| p[0] == p[1])
            || ids.iter().any(|id| !(1..=5).contains(id))
        {
            return Err("Profil actif absent ou mémoires incohérentes.".into());
        }
        let first = self.sensor_registers(0);
        let alt = self.sensor_registers(1);
        let alt_check = self.sensor_registers(1);
        let check = self.sensor_registers(0);
        if self.mapping_slot()? != slot
            || self.mapping_identity() != Some(identity)
            || !self.wireless_protocol()
            || self.inspect_tracking()? != report
        {
            return Err(
                "La souris, la mémoire ou le réglage de levée a changé pendant le relevé.".into(),
            );
        }
        let capture = |before: Value, after: Value| {
            if before == after {
                json!({"stable":true,"registers":before})
            } else {
                json!({"stable":false,"registers":before,"second_read":after})
            }
        };
        report["sensor_classes"] = json!([capture(first, check), capture(alt, alt_check)]);
        report["active_slot"] = json!(slot);
        report["enabled_slots"] = json!(ids);
        report["firmware"] = json!("2.04");
        Ok(report)
    }
}

/// Read-only even for profiles permitting edits. Never claims a physical
/// threshold when the firmware reports no active tracking distance.
pub fn inspect_mouse_tracking() -> Result<Value, String> {
    let endpoint = Endpoint::find(Device::Mouse)?.ok_or("Souris absente.")?;
    session(Device::Mouse, endpoint).detailed_tracking()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn initial_receiver_mode_cannot_trigger_a_write_or_invent_a_distance() {
        let io = Session {
            device: Device::Mouse,
            pid: 0x007d,
            exchange: |p: &Packet| {
                Ok(match (p[7], p[8]) {
                    (0, 0x81) => vec![2, 4],
                    (0, 0x84) => vec![0, 0],
                    (11, 0x83) => vec![0, 4, 0],
                    (11, 0x8b) => vec![0, 4, 0, 0],
                    (_, cmd) if cmd >= 128 => return Err("optional".into()),
                    _ => panic!("attempted to modify the initial state"),
                })
            },
        };
        assert!(parameters(0).is_err());
        let report = io.inspect_tracking().unwrap();
        assert_eq!(report["editable"], false);
        assert!(report["distance_mm"].is_null());
        assert_eq!(report["lift_register"], json!([0, 0]));
        let mut reason = None;
        let observed = io.read_advanced_status(&mut reason);
        assert_eq!(reason.as_deref(), Some(INITIAL));
        assert!(!observed.selected[A::SENSOR]);
        for code in 0..=6 {
            let mut wanted = A {
                tracking: code,
                ..Default::default()
            };
            wanted.selected[A::SENSOR] = true;
            assert!(io.apply_advanced(&wanted).is_err());
        }
    }

    #[test]
    fn sensor_inspection_displays_real_asymmetric_pair_and_rejects_unstable_reply() {
        let changed = Cell::new(false);
        let io = Session {
            device: Device::Mouse,
            pid: 0x007d,
            exchange: |p: &Packet| {
                Ok(match (p[7], p[8]) {
                    (11, 0x83) => vec![0, 4, 0],
                    (11, 0x8b) => vec![0, 4, 2, if changed.replace(false) { 0 } else { 1 }],
                    _ => panic!("only two sensor reads are expected"),
                })
            },
        };
        let report = io.inspect_tracking().unwrap();
        assert_eq!(report["editable"], true);
        assert_eq!(report["lift_mm"], 3);
        assert_eq!(report["landing_mm"], 1);
        changed.set(true);
        assert!(io.inspect_tracking().is_err());
    }

    #[test]
    fn custom_surfaces_stay_protected() {
        for mode in 3..=6 {
            let io = Session {
                device: Device::Mouse,
                pid: 0x007d,
                exchange: |p: &Packet| {
                    Ok(match (p[7], p[8]) {
                        (11, 0x83) => vec![0, 4, 1],
                        (11, 0x8b) => vec![0, 4, mode, 0],
                        _ => panic!("custom surface must remain untouched"),
                    })
                },
            };
            assert_eq!(io.inspect_tracking().unwrap()["editable"], false);
            assert!(io.read_tracking().is_err());
        }
    }

    #[test]
    fn wireless_sensor_diagnostic_checks_both_classes_without_trusting_an_echo() {
        let reads = Cell::new(0);
        let io = Session {
            device: Device::Mouse,
            pid: 0x007d,
            exchange: |p: &Packet| {
                assert!(p[8] >= 0x80);
                Ok(match (p[7], p[8]) {
                    (0, 0x81) => vec![2, 4],
                    (0, 0x84) => vec![0, 0],
                    (0, 0x82) => b"MOCK-DAV2".to_vec(),
                    (5, 0x84) => vec![1],
                    (5, 0x80) => vec![2],
                    (5, 0x81) => vec![5, 1, 3],
                    (11, cmd @ (0x83 | 0x8b | 0x85 | 0x8c | 0x8d)) => {
                        assert_eq!(p[10], 4);
                        assert_eq!(
                            p[6],
                            match cmd {
                                0x83 => 3,
                                0x8b => 4,
                                0x85 => 10,
                                _ => 18,
                            }
                        );
                        if p[9] == 1 {
                            reads.set(reads.get() + 1);
                        }
                        let mut payload = vec![0; p[6] as usize];
                        payload[1] = 4;
                        payload
                    }
                    _ => panic!("Unexpected command"),
                })
            },
        };
        let report = io.detailed_tracking().unwrap();
        assert_eq!(reads.get(), 10);
        assert_eq!(report["active_slot"], 1);
        assert_eq!(report["enabled_slots"], json!([1, 3]));
        assert_eq!(report["sensor_classes"][0]["stable"], true);
        assert_eq!(
            report["sensor_classes"][0]["registers"]["state"]["valid"],
            true
        );
        assert_eq!(
            report["sensor_classes"][1]["registers"]["state"]["valid"],
            false
        );
        assert_eq!(report["editable"], false);
        assert!(!report.to_string().contains("MOCK-DAV2"));
    }
}
