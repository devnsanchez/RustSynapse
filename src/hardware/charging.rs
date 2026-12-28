//! Optional software indicator on the original 1532:007E. The dock has one
//! RGB zone. Read battery and charging state on the DeathAdder, never issue
//! mouse charge commands to the dock. Its documented 0F:02 effects use
//! VARSTORE, so limit writes and explicitly restore before a normal shutdown.
//! https://github.com/openrazer/openrazer/blob/master/driver/razeraccessory_driver.c
use super::{Endpoint, Packet, TX, decode_effect, effect_args, report, zone_read};
use crate::{
    Device, Effect,
    hardware::{Session, battery_percent},
};
use serde::{Deserialize, Serialize};

/// Preferences alone never authorize playback. Thresholds are inclusive
/// upper bounds for the first three bands, with the last extending to 100%.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockPalette {
    pub thresholds: [u8; 3],
    pub colors: [[u8; 3]; 4],
    pub charging_only: bool,
}

impl Default for DockPalette {
    fn default() -> Self {
        Self {
            thresholds: [25, 50, 75],
            colors: [[255, 38, 38], [255, 117, 18], [255, 219, 35], [45, 237, 82]],
            charging_only: true,
        }
    }
}

impl DockPalette {
    pub fn validate(self) -> Result<(), String> {
        let [a, b, c] = self.thresholds;
        if a == 0 || a >= b || b >= c || c >= 100 {
            return Err("Choisis trois seuils croissants de 1 à 99 %.".into());
        }
        Ok(())
    }

    /// None means the original dock effect, including when off the charger.
    pub fn sample(self, level: u8, charging: bool) -> Option<(Effect, [u8; 3])> {
        if level > 100 || (self.charging_only && !charging) {
            return None;
        }
        let band = self.thresholds.partition_point(|upper| level > *upper);
        let effect = if charging && level < 100 {
            Effect::Breathing
        } else {
            Effect::Static
        };
        Some((effect, self.colors[band]))
    }
}

fn battery(
    mouse: &Session<impl Fn(&Packet) -> Result<Vec<u8>, String>>,
) -> Result<(u8, bool), String> {
    if mouse.device != Device::Mouse || !matches!(mouse.pid, 0x007c | 0x007d) {
        return Err("Souris incompatible avec l’indicateur.".into());
    }
    let level = mouse.get(7, 0x80, 2, &[], 2)?;
    let charging = mouse.get(7, 0x84, 2, &[], 2)?;
    if level[0] != 0 || charging[0] != 0 || charging[1] > 1 {
        return Err("Charge de la souris non confirmée.".into());
    }
    Ok((battery_percent(level[1]), charging[1] == 1))
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Image {
    brightness: u8,
    args: Vec<u8>,
}

impl Image {
    fn read(exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        // Keep the raw brightness. Even two levels rounding to the same
        // displayed percentage are distinct when detecting an external edit.
        let brightness = zone_read(exchange, 0x84, 3, 3)?[2];
        let data = zone_read(exchange, 0x82, 80, 6)?;
        let unknown = "Effet du dock non reproductible. Éclairage laissé intact.";
        let effect = decode_effect(&data).ok_or(unknown)?;
        let rgb = if effect.uses_color() {
            [data[6], data[7], data[8]]
        } else {
            [0; 3]
        };
        let args = effect_args(effect, rgb)?;
        // The GET echoes 0 or 1 for storage and 5 for the LED. The SET uses
        // store 1 and LED 0. Require an exact match for variant, speed and RGB.
        if data[0] > 1 || !data[2..].starts_with(&args[2..]) {
            return Err(unknown.into());
        }
        Ok(Self { brightness, args })
    }

    fn write(&self, exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>) -> Result<(), String> {
        // Send just the vetted effect command, never brightness or opaque
        // bytes copied from the device. Never retry a SET after a lost ACK.
        exchange(&report(TX, self.args.len() as u8, 0x0f, 2, &self.args)?)?;
        if Self::read(exchange)? != *self {
            return Err("L’effet ou la luminosité du dock diffère après relecture.".into());
        }
        Ok(())
    }
}

struct Watch {
    original: Image,
    expected: Image,
    pending: Option<Image>,
}

impl Watch {
    fn begin(exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let original = Image::read(exchange)?;
        Ok(Self {
            expected: original.clone(),
            original,
            pending: None,
        })
    }

    fn update(
        &mut self,
        exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>,
        target: Option<(Effect, [u8; 3])>,
    ) -> Result<(), String> {
        if self.pending.is_some() || Image::read(exchange)? != self.expected {
            return Err("Éclairage du dock modifié. Indicateur suspendu.".into());
        }
        let next = match target {
            Some((effect, rgb)) => Image {
                brightness: self.original.brightness,
                args: effect_args(effect, rgb)?,
            },
            None => self.original.clone(),
        };
        if next != self.expected {
            // A write can succeed even if the acknowledgement is lost. Keep
            // both possible states until a fresh GET establishes ownership.
            self.pending = Some(next.clone());
            next.write(exchange)?;
            self.expected = next;
            self.pending = None;
        }
        Ok(())
    }

    fn restore(
        &self,
        exchange: &impl Fn(&Packet) -> Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        let live = Image::read(exchange)?;
        if live == self.original {
            return Ok(());
        }
        if live != self.expected && self.pending.as_ref() != Some(&live) {
            return Err("Un autre réglage a été détecté sur le dock et conservé.".into());
        }
        // Even a lost final acknowledgement may correspond to a completed
        // restore. Check once more without sending the SET a second time.
        self.original.write(exchange).or_else(|error| {
            if Image::read(exchange)? == self.original {
                Ok(())
            } else {
                Err(error)
            }
        })
    }
}

/// Owned endpoints cannot silently retarget a replacement device. Call
/// finish() on stop, read error and exit. Dropping alone does no HID I/O.
pub struct DockIndicator {
    mouse: Endpoint,
    dock: Endpoint,
    palette: DockPalette,
    watch: Watch,
}

impl DockIndicator {
    pub fn start(palette: DockPalette, mouse_pid: u16) -> Result<Self, String> {
        palette.validate()?;
        let mouse = Endpoint::find(Device::Mouse)?.ok_or("Souris déconnectée.")?;
        if mouse.pid != mouse_pid {
            return Err("La souris a changé. Actualise les appareils.".into());
        }
        let dock = Endpoint::find_dock()?.ok_or("Dock déconnecté.")?;
        let watch = Watch::begin(&|packet| dock.exchange(packet))?;
        let mut session = Self {
            mouse,
            dock,
            palette,
            watch,
        };
        if let Err(error) = session.tick() {
            return Err(match session.finish() {
                Ok(_) => format!("{error} Éclairage initial vérifié."),
                Err(reason) => format!("{error} {reason}"),
            });
        }
        Ok(session)
    }

    pub fn tick(&mut self) -> Result<(), String> {
        let (level, charging) = battery(&Session {
            device: Device::Mouse,
            pid: self.mouse.pid,
            exchange: |p: &Packet| self.mouse.exchange(p),
        })?;
        self.watch.update(
            &|packet| self.dock.exchange(packet),
            self.palette.sample(level, charging),
        )
    }

    pub fn finish(self) -> Result<String, String> {
        self.watch
            .restore(&|packet| self.dock.exchange(packet))
            .map_err(|why| format!("Restauration du dock non confirmée. {why}"))?;
        Ok("Indicateur arrêté. Éclairage initial du dock vérifié.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Dock {
        raw: Cell<u8>,
        data: RefCell<Vec<u8>>,
        writes: Cell<usize>,
        lose_ack: Cell<bool>,
        ignore: Cell<bool>,
    }

    impl Dock {
        fn new(data: Vec<u8>) -> Self {
            Self {
                raw: Cell::new(222),
                data: RefCell::new(data),
                writes: Cell::new(0),
                lose_ack: Cell::new(false),
                ignore: Cell::new(false),
            }
        }

        fn exchange(&self, req: &Packet) -> Result<Vec<u8>, String> {
            assert_eq!(req[2], 0x3f);
            assert_eq!(req[7], 0x0f);
            if req[8] >= 128 {
                assert_eq!(&req[9..11], &[1, 5]);
            }
            match req[8] {
                0x84 => Ok(vec![1, 5, self.raw.get()]),
                0x82 => Ok(self.data.borrow().clone()),
                2 => {
                    assert_eq!(&req[9..11], &[1, 0]);
                    self.writes.set(self.writes.get() + 1);
                    if !self.ignore.get() {
                        let mut data = req[9..9 + usize::from(req[6])].to_vec();
                        data[..2].copy_from_slice(&[0, 5]);
                        self.data.replace(data);
                    }
                    if self.lose_ack.replace(false) {
                        Err("ACK perdu.".into())
                    } else {
                        Ok(vec![])
                    }
                }
                _ => panic!("Aucun autre SET, y compris la luminosité"),
            }
        }
    }

    #[test]
    fn charge_thresholds_are_inclusive_and_full_charge_is_static() {
        let palette = DockPalette::default();
        for (level, band) in [
            (0, 0),
            (25, 0),
            (26, 1),
            (50, 1),
            (51, 2),
            (75, 2),
            (76, 3),
            (99, 3),
        ] {
            assert_eq!(
                palette.sample(level, true),
                Some((Effect::Breathing, palette.colors[band]))
            );
            assert_eq!(palette.sample(level, false), None);
        }
        assert_eq!(
            palette.sample(100, true),
            Some((Effect::Static, palette.colors[3]))
        );
        let continuous = DockPalette {
            charging_only: false,
            ..palette
        };
        assert_eq!(
            continuous.sample(42, false),
            Some((Effect::Static, palette.colors[1]))
        );
        for thresholds in [[0, 40, 90], [10, 10, 80], [25, 30, 29], [40, 60, 100]] {
            assert!(
                DockPalette {
                    thresholds,
                    ..palette
                }
                .validate()
                .is_err()
            );
        }
    }

    #[test]
    fn battery_queries_only_use_mouse_gets_and_reject_unknown_flags() {
        for flag in [0, 1, 2] {
            let session = Session {
                device: Device::Mouse,
                pid: 0x007d,
                exchange: |req: &Packet| {
                    assert_eq!(req[7], 7);
                    Ok(match req[8] {
                        0x80 => vec![0, 245],
                        0x84 => vec![0, flag],
                        _ => panic!("Aucun autre rapport souris"),
                    })
                },
            };
            if flag == 2 {
                assert!(battery(&session).is_err());
            } else {
                assert_eq!(battery(&session), Ok((96, flag == 1)));
            }
        }
    }

    #[test]
    fn starting_requires_a_complete_reproducible_original_without_any_set() {
        for bad in [
            vec![0, 0, 3, 0, 0, 0],
            vec![0, 5, 1, 0, 0, 1, 12, 34],
            vec![0, 5, 2, 1, 0, 2, 12, 34, 56, 1, 2, 3],
            vec![0, 5, 2, 1, 9, 1, 12, 34, 56],
            vec![0, 5, 8, 0, 0, 0],
        ] {
            let dock = Dock::new(bad);
            assert!(Watch::begin(&|r| dock.exchange(r)).is_err());
            assert_eq!(dock.writes.get(), 0);
        }
        assert!(
            Watch::begin(&|req| {
                assert_eq!(req[8], 0x84);
                Err("Luminosité illisible.".into())
            })
            .is_err()
        );
    }

    #[test]
    fn stable_bands_skip_writes_and_both_undocking_and_stop_restore_the_initial_effect() {
        for initial in [
            vec![0, 5, 3, 0, 0, 0],
            vec![0, 5, 0, 0, 0, 0],
            vec![0, 5, 1, 0, 0, 1, 36, 142, 31],
            vec![0, 5, 2, 1, 0, 1, 20, 30, 40],
        ] {
            let dock = Dock::new(initial.clone());
            let send = |r: &Packet| dock.exchange(r);
            let mut watch = Watch::begin(&send).unwrap();
            let palette = DockPalette::default();
            for level in [76, 80, 83, 91, 99] {
                watch.update(&send, palette.sample(level, true)).unwrap();
            }
            assert_eq!(dock.writes.get(), 1);
            watch.update(&send, palette.sample(100, true)).unwrap();
            assert_eq!(dock.writes.get(), 2);
            watch.update(&send, palette.sample(100, false)).unwrap();
            watch.update(&send, palette.sample(97, false)).unwrap();
            assert_eq!(dock.writes.get(), 3);
            assert_eq!(*dock.data.borrow(), initial);
            watch.update(&send, palette.sample(35, true)).unwrap();
            watch.restore(&send).unwrap();
            assert_eq!(dock.writes.get(), 5);
            assert_eq!(*dock.data.borrow(), initial);
            assert_eq!(dock.raw.get(), 222);
        }
    }

    #[test]
    fn external_change_is_never_overwritten_even_by_cleanup() {
        for brightness in [false, true] {
            let dock = Dock::new(vec![0, 5, 3, 0, 0, 0]);
            let send = |r: &Packet| dock.exchange(r);
            let mut watch = Watch::begin(&send).unwrap();
            watch
                .update(&send, DockPalette::default().sample(22, true))
                .unwrap();
            if brightness {
                dock.raw.set(223);
            } else {
                dock.data.replace(vec![0, 5, 1, 0, 0, 1, 128, 64, 255]);
            }
            assert!(watch.update(&send, None).is_err());
            assert!(watch.restore(&send).is_err());
            assert_eq!(dock.writes.get(), 1);
        }
    }

    #[test]
    fn lost_ack_is_not_replayed_and_restore_requires_readback() {
        let initial = vec![0, 5, 3, 0, 0, 0];
        let dock = Dock::new(initial.clone());
        let send = |r: &Packet| dock.exchange(r);
        let mut watch = Watch::begin(&send).unwrap();
        let target = DockPalette::default().sample(67, true);
        dock.lose_ack.set(true);
        assert!(watch.update(&send, target).is_err());
        assert!(watch.update(&send, target).is_err());
        assert_eq!(dock.writes.get(), 1);
        dock.lose_ack.set(true);
        watch.restore(&send).unwrap();
        assert_eq!(dock.writes.get(), 2);
        assert_eq!(*dock.data.borrow(), initial);
        let mut watch = Watch::begin(&send).unwrap();
        dock.ignore.set(true);
        assert!(watch.update(&send, target).is_err());
        watch.restore(&send).unwrap();
        assert_eq!(dock.writes.get(), 3);
        dock.ignore.set(false);
        let mut watch = Watch::begin(&send).unwrap();
        watch.update(&send, target).unwrap();
        dock.ignore.set(true);
        assert!(watch.restore(&send).is_err());
    }
}
