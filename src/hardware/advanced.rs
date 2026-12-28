//! OpenSynapse RazerHidMouseProtocol, RazerHidDeviceService.GameMode and
//! RazerSurfaceCalibrationClient (Smart0). No profile switching or sampling.
use super::{Endpoint, Packet, Session, battery_percent, session};
use crate::{Advanced as A, Device, DpiStages, Settings};

mod tracking;
pub use tracking::inspect_mouse_tracking;

const LABELS: [&str; 7] = [
    "Paliers DPI",
    "Veille",
    "Seuil de batterie",
    "Détection du capteur",
    "Mode jeu",
    "Veille automatique",
    "Atténuation",
];

fn parse_stages(slot: u8, data: &[u8]) -> Result<(DpiStages, [u16; 5]), String> {
    let bad = "Table de paliers DPI non reconnue.";
    if slot == 0
        || data.len() < 10
        || data[0] != slot
        || !(1..=5).contains(&data[2])
        || data[3] > 1
        || data.len() < 3 + usize::from(data[2]) * 7
    {
        return Err(bad.into());
    }
    let mut stages = DpiStages {
        slot,
        count: data[2],
        active: data[1],
        ..DpiStages::default()
    };
    let mut metadata = [0u16; 5];
    for (i, p) in data[3..]
        .as_chunks::<7>()
        .0
        .iter()
        .take(stages.count as usize)
        .enumerate()
    {
        // Firmware may number its returned rows from 0 or 1. Active is one-based.
        if p[0] != data[3] + i as u8 {
            return Err(bad.into());
        }
        stages.xy[i] = [
            u16::from_be_bytes([p[1], p[2]]),
            u16::from_be_bytes([p[3], p[4]]),
        ];
        metadata[i] = u16::from_be_bytes([p[5], p[6]]);
    }
    if !stages.valid() {
        return Err(bad.into());
    }
    Ok((stages, metadata))
}

fn encode_stages(stages: DpiStages, metadata: [u16; 5]) -> Result<Vec<u8>, String> {
    if stages.slot == 0 || !stages.valid() {
        return Err("Paliers DPI ou mémoire non valides.".into());
    }
    let mut data = vec![stages.slot, stages.active, stages.count];
    for (i, ([x, y], z)) in stages
        .xy
        .into_iter()
        .zip(metadata)
        .take(stages.count as usize)
        .enumerate()
    {
        data.push(i as u8);
        data.extend(x.to_be_bytes());
        data.extend(y.to_be_bytes());
        data.extend(z.to_be_bytes());
    }
    Ok(data)
}

fn flag(value: u8) -> Result<bool, String> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err("Réponse binaire incorrecte.".into()),
    }
}

struct Change {
    group: usize,
    class: u8,
    command: u8,
    data: Vec<u8>,
    expected_sensor: Option<u8>,
}

fn command(group: usize, a: &A, metadata: [u16; 5]) -> Result<Change, String> {
    let (class, command, data) = match group {
        A::STAGES => (4, 6, encode_stages(a.stages, metadata)?),
        A::IDLE => (7, 3, a.idle_seconds.to_be_bytes().to_vec()),
        A::LOW => (
            7,
            1,
            vec![(u16::from(a.low_battery) * 255).div_ceil(100) as u8],
        ),
        A::SENSOR => (11, 11, tracking::parameters(a.tracking)?.to_vec()),
        A::GAME => (3, 0, vec![1, 8, u8::from(a.game)]),
        A::SLEEP => (7, 8, vec![0, u8::from(a.auto_sleep)]),
        A::DIM => {
            let [hi, lo] = a.dim_seconds.to_be_bytes();
            (7, 11, vec![0, u8::from(a.dim), hi, lo, a.dim_percent])
        }
        _ => return Err("Groupe inconnu.".into()),
    };
    Ok(Change {
        group,
        class,
        command,
        data,
        expected_sensor: None,
    })
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Session<F> {
    fn active_slot(&self) -> Result<u8, String> {
        let slot = self.get(5, 0x84, 1, &[], 1)?[0];
        if slot == 0 {
            return Err("Mémoire active non identifiée.".into());
        }
        Ok(slot)
    }

    pub(super) fn query(&self, group: usize, state: &mut A) -> Result<[u16; 5], String> {
        let mut metadata = [0; 5];
        let bad = "Réponse non reconnue.";
        match (self.device, group) {
            (Device::Mouse, A::STAGES) => {
                let slot = self.active_slot()?;
                let data = self.get(4, 0x86, 80, &[slot], 10)?;
                (state.stages, metadata) = parse_stages(slot, &data)?;
            }
            (Device::Mouse, A::IDLE) => {
                let data = self.get(7, 0x83, 2, &[], 2)?;
                state.idle_seconds = u16::from_be_bytes([data[0], data[1]]);
            }
            (Device::Mouse, A::LOW) => {
                let raw = self.get(7, 0x81, 1, &[], 1)?[0];
                // Some firmware truncates to a byte. Round that value back to
                // the nearest 5% step only when within one percentage point.
                let percent = battery_percent(raw);
                let rounded = (percent + 2) / 5 * 5;
                if percent.abs_diff(rounded) > 1 {
                    return Err(bad.into());
                }
                state.low_battery = rounded;
            }
            (Device::Mouse, A::SENSOR) => {
                state.tracking = self.read_tracking()?;
            }
            (Device::Keyboard, A::GAME) => {
                let data = self.get(3, 0x80, 3, &[1, 8], 3)?;
                if data[..2] != [1, 8] {
                    return Err(bad.into());
                }
                state.game = flag(data[2])?;
            }
            (_, A::SLEEP) if matches!(self.pid, 0x0292 | 0x007c) => {
                let data = self.get(7, 0x88, 2, &[0], 2)?;
                if data[0] != 0 {
                    return Err(bad.into());
                }
                state.auto_sleep = flag(data[1])?;
            }
            (Device::Keyboard, A::DIM) if self.pid == 0x0292 => {
                let data = self.get(7, 0x8b, 5, &[0], 5)?;
                if data[0] != 0 {
                    return Err(bad.into());
                }
                state.dim = flag(data[1])?;
                state.dim_seconds = u16::from_be_bytes([data[2], data[3]]);
                state.dim_percent = data[4];
            }
            _ => return Err("Réglage non disponible pour cette connexion.".into()),
        }
        if !state.valid() {
            return Err(bad.into());
        }
        state.selected[group] = true;
        Ok(metadata)
    }

    #[cfg(test)]
    pub(super) fn read_advanced(&self) -> A {
        self.read_advanced_status(&mut None)
    }

    pub(super) fn read_advanced_status(&self, sensor: &mut Option<String>) -> A {
        let mut state = A::default();
        *sensor = None;
        for group in 0..LABELS.len() {
            let mut candidate = state;
            match self.query(group, &mut candidate) {
                Ok(_) => state = candidate,
                Err(reason) if self.device == Device::Mouse && group == A::SENSOR => {
                    *sensor = Some(reason)
                }
                Err(_) => {}
            }
        }
        state
    }

    fn plan(&self, wanted: &A) -> Result<Vec<Change>, String> {
        if !wanted.valid() || !wanted.selected.contains(&true) {
            return Err("Sélectionne au moins un réglage valide.".into());
        }
        let mut changes = vec![];
        for (group, name) in LABELS.iter().enumerate() {
            if !wanted.selected[group] {
                continue;
            }
            let mut current = A::default();
            let metadata = self
                .query(group, &mut current)
                .map_err(|e| format!("{name} · {e}"))?;
            if group == A::STAGES && wanted.stages.slot != current.stages.slot {
                return Err("La mémoire active a changé. Relis les valeurs de la souris.".into());
            }
            let mut change = command(group, wanted, metadata)?;
            if command(group, &current, metadata)?.data != change.data {
                if group == A::SENSOR {
                    change.expected_sensor = Some(current.tracking);
                }
                changes.push(change);
            }
        }
        Ok(changes)
    }

    pub(super) fn apply_advanced(&self, wanted: &A) -> Result<(), String> {
        // Every selected group must have a successful GET before the first SET.
        // Firmware-owned Z values are merged from that GET, never from a profile.
        let changes = self.plan(wanted)?;
        for change in changes {
            let group = change.group;
            if group == A::STAGES && self.active_slot()? != wanted.stages.slot {
                return Err("Changement de mémoire. Envoi interrompu.".into());
            }
            if let Some(expected) = change.expected_sensor {
                self.prepare_tracking_change(expected)?;
            }
            self.set(change.class, change.command, &change.data)
                .map_err(|e| {
                    format!("{} · {e} Vérifie les réglages déjà envoyés.", LABELS[group])
                })?;
            let mut after = A::default();
            let metadata = self.query(group, &mut after).map_err(|e| {
                format!(
                    "{} · Envoi effectué, relecture impossible. {e}",
                    LABELS[group]
                )
            })?;
            // Firmware can update the Z metadata while applying the new X/Y values.
            if command(group, wanted, metadata)?.data != command(group, &after, metadata)?.data {
                return Err(format!(
                    "{} · Valeur différente après relecture. Envoi interrompu.",
                    LABELS[group]
                ));
            }
        }
        Ok(())
    }
}

pub fn apply_advanced(device: Device, settings: &Settings) -> Result<(), String> {
    let endpoint =
        Endpoint::find(device)?.ok_or_else(|| format!("{} déconnecté.", device.name()))?;
    session(device, endpoint).apply_advanced(&settings.advanced)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn wanted(code: u8) -> A {
        let mut a = A {
            tracking: code,
            ..Default::default()
        };
        a.selected[A::SENSOR] = true;
        a
    }

    #[test]
    fn smart_tracking_uses_only_lift_command_for_six_known_choices() {
        for (code, mode, height) in [
            (1, 1, 0),
            (2, 1, 1),
            (3, 1, 2),
            (4, 2, 0),
            (5, 2, 1),
            (6, 2, 2),
        ] {
            let reading = Cell::new([0, 4, 1, 1]);
            let writes = Cell::new(0);
            let mouse = Session {
                device: Device::Mouse,
                pid: 0x007d,
                exchange: |p: &Packet| {
                    assert_eq!(p[7], 11);
                    assert_eq!(&p[9..11], &[0, 4]);
                    match p[8] {
                        0x83 => Ok(vec![0, 4, 0]),
                        0x8b => Ok(reading.get().to_vec()),
                        0x0b => {
                            assert_eq!(p[6], 4);
                            assert_eq!(&p[9..13], &[0, 4, mode, height]);
                            reading.set([0, 4, mode, height]);
                            writes.set(writes.get() + 1);
                            Ok(Vec::new())
                        }
                        _ => panic!("unexpected sensor command"),
                    }
                },
            };
            mouse.apply_advanced(&wanted(code)).unwrap();
            mouse.apply_advanced(&wanted(code)).unwrap();
            assert_eq!(writes.get(), i32::from(code != 2));
            assert_eq!(mouse.read_tracking().unwrap(), code);
        }
    }

    #[test]
    fn interrupted_or_inconsistent_sensor_read_never_writes() {
        for lift in [
            vec![0, 4, 1],
            vec![0, 4, 1, 3],
            vec![0, 4, 2, 255],
            vec![0, 4, 3, 0],
            vec![0, 4, 6, 0],
            vec![0, 5, 1, 2],
        ] {
            let mouse = Session {
                device: Device::Mouse,
                pid: 0x007d,
                exchange: |p: &Packet| match (p[7], p[8]) {
                    (11, 0x83) => Ok(vec![0, 4, 0]),
                    (11, 0x8b) => Ok(lift.clone()),
                    _ => panic!("unexpected command"),
                },
            };
            assert!(mouse.apply_advanced(&wanted(4)).is_err());
        }
        let changed = Cell::new(false);
        let mouse = Session {
            device: Device::Mouse,
            pid: 0x007d,
            exchange: |p: &Packet| match (p[7], p[8]) {
                (11, 0x83) => Ok(vec![0, 4, 0]),
                (11, 0x8b) => Ok(vec![0, 4, 1, u8::from(changed.replace(true))]),
                _ => panic!("unexpected command"),
            },
        };
        assert!(mouse.apply_advanced(&wanted(4)).is_err());
    }
}
