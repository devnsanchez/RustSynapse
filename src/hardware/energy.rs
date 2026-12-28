//! Brightness-only power saving. Hold the original HID endpoints throughout
//! the session, preserve raw levels and never rewrite an effect or profile.
use super::{Device, Endpoint, Packet, report, transaction};
use std::time::Duration;

struct Light<F> {
    pid: u16,
    exchange: F,
    original: Option<u8>,
}
fn selectors(pid: u16) -> Result<(u8, u8, u8), String> {
    Ok(match pid {
        0x007e => (0x3f, 5, 0),
        0x007c | 0x007d => (transaction(pid), 4, 4),
        0x02a6 | 0x0290 | 0x0292 => (transaction(pid), 5, 5),
        _ => return Err("Éclairage inconnu.".into()),
    })
}

impl<F: Fn(&Packet) -> Result<Vec<u8>, String>> Light<F> {
    fn read(&self) -> Result<u8, String> {
        let (tx, read, _) = selectors(self.pid)?;
        let data = (self.exchange)(&report(tx, 3, 15, 0x84, &[1, read])?)?;
        if data.len() < 3 || data[1] != read {
            return Err("Zone de luminosité non confirmée.".into());
        }
        Ok(data[2])
    }
    fn set(&self, value: u8) -> Result<(), String> {
        let (tx, _, zone) = selectors(self.pid)?;
        let ack = (self.exchange)(&report(tx, 3, 15, 4, &[1, zone, value])?);
        if self.read()? == value {
            Ok(())
        } else {
            Err(ack
                .err()
                .unwrap_or_else(|| "Luminosité non confirmée.".into()))
        }
    }
    fn turn_off(&mut self, expected: u8) -> Result<(), String> {
        if self.original.is_some() || self.read()? != expected {
            return Err("Luminosité modifiée depuis la lecture.".into());
        }
        if expected > 0 {
            self.original = Some(expected);
            self.set(0)?;
        }
        Ok(())
    }
    fn restore(&mut self) -> Result<(), String> {
        if let Some(value) = self.original {
            let actual = self.read()?;
            if actual == 0 {
                self.set(value)?;
            } else if actual != value {
                self.original = None;
                return Err("Changement externe de luminosité conservé.".into());
            }
            self.original = None;
        }
        Ok(())
    }
}

type Io = Box<dyn Fn(&Packet) -> Result<Vec<u8>, String>>;
pub struct Lights(Vec<Light<Io>>);
impl Lights {
    pub fn connect(pids: [Option<u16>; 3]) -> Result<Self, String> {
        let mut lights = Vec::new();
        for (i, pid) in pids.into_iter().enumerate() {
            let Some(pid) = pid else { continue };
            let ep = match i {
                0 => Endpoint::find(Device::Mouse)?,
                1 => Endpoint::find(Device::Keyboard)?,
                _ => Endpoint::find_dock()?,
            }
            .filter(|ep| ep.pid == pid)
            .ok_or("Appareil absent ou remplacé.")?;
            let io: Io = Box::new(move |p| ep.exchange(p));
            let light = Light {
                pid,
                exchange: io,
                original: None,
            };
            light.read()?;
            lights.push(light);
        }
        if lights.is_empty() {
            return Err("Choisis un appareil.".into());
        }
        Ok(Self(lights))
    }
    fn levels(&self) -> Result<Vec<u8>, String> {
        self.0.iter().map(Light::read).collect()
    }
    pub fn pending(&self) -> bool {
        self.0.iter().any(|d| d.original.is_some())
    }
    pub fn restore(&mut self) -> Result<(), String> {
        let mut errors = Vec::new();
        for light in &mut self.0 {
            if let Err(e) = light.restore() {
                errors.push(format!("{:04X} · {e}", light.pid));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join(" "))
        }
    }
    pub fn sleep(&mut self, blocked: impl Fn() -> bool) -> Result<Vec<u8>, String> {
        let levels = self.levels()?;
        for (light, &value) in self.0.iter_mut().zip(&levels) {
            let response = if blocked() {
                Err("Synapse a démarré.".to_string())
            } else {
                light.turn_off(value)
            };
            if let Err(e) = response {
                let rollback = self.restore().err().unwrap_or_default();
                return Err(format!("{e} {rollback}"));
            }
        }
        Ok(levels)
    }
    pub fn test(&mut self, blocked: impl Fn() -> bool) -> Result<Vec<(u16, u8)>, String> {
        let before = self.sleep(blocked)?;
        std::thread::sleep(Duration::from_millis(900));
        let dark = self.levels();
        self.restore()?;
        if !dark?.iter().all(|&x| x == 0) || self.levels()? != before {
            return Err("Écart de luminosité pendant l’essai.".into());
        }
        Ok(self.0.iter().zip(before).map(|(d, l)| (d.pid, l)).collect())
    }
}
impl Drop for Lights {
    fn drop(&mut self) {
        if self.pending() {
            let _ = self.restore();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    fn fake(pid: u16, level: u8, fail: bool) -> (Light<Io>, Rc<Cell<u8>>) {
        let raw = Rc::new(Cell::new(level));
        let v = raw.clone();
        let io: Io = Box::new(move |p| {
            assert_eq!(p[7], 15);
            let (_, read, write) = selectors(pid).unwrap();
            assert_eq!(p[9], 1);
            match p[8] {
                0x84 => {
                    assert_eq!(p[10], read);
                    Ok(vec![1, read, v.get()])
                }
                4 => {
                    assert_eq!(p[10], write);
                    if fail {
                        return Err("refus".into());
                    }
                    v.set(p[11]);
                    Ok(vec![])
                }
                _ => panic!(),
            }
        });
        (
            Light {
                pid,
                exchange: io,
                original: None,
            },
            raw,
        )
    }
    #[test]
    fn rollback_every_light_on_failure() {
        let (a, x) = fake(0x007d, 127, false);
        let (b, y) = fake(0x02a6, 1, false);
        let (c, z) = fake(0x007e, 200, true);
        let mut lights = Lights(vec![a, b, c]);
        assert!(lights.sleep(|| false).is_err());
        assert_eq!((x.get(), y.get(), z.get()), (127, 1, 200));
        assert!(!lights.pending());
    }
    #[test]
    fn external_change_and_already_off_are_preserved() {
        let (a, x) = fake(0x007d, 0, true);
        let (b, y) = fake(0x02a6, 42, false);
        let (c, z) = fake(0x007e, 136, false);
        let mut lights = Lights(vec![a, b, c]);
        lights.sleep(|| false).unwrap();
        assert_eq!(y.get(), 0);
        assert_eq!(z.get(), 0);
        y.set(16);
        assert!(lights.restore().is_err());
        assert_eq!((x.get(), y.get(), z.get()), (0, 16, 136));
        assert!(!lights.pending());
    }
}
