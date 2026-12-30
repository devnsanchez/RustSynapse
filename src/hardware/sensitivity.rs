//! Only the volatile DPI register is changed. Keep the same HID handle while
//! a clutch is held and never overwrite a later change from another source.
use super::{Device, Endpoint, Packet, Session, encode_xy};
use crate::{Advanced, DpiStages};

#[derive(Debug, Clone, Copy)]
pub enum DpiChange {
    Set(u16),
    Adjust(i16),
    Next,
    Previous,
    Cycle,
}
impl DpiChange {
    fn target(self, old: (u16, u16), stages: Option<DpiStages>) -> Result<(u16, u16), String> {
        let target = match self {
            Self::Set(n) => (n, n),
            Self::Adjust(n) => (
                old.0.saturating_add_signed(n).clamp(100, 20000),
                old.1.saturating_add_signed(n).clamp(100, 20000),
            ),
            other => {
                let stages = stages
                    .filter(DpiStages::valid)
                    .ok_or("Paliers indisponibles.")?;
                let list = &stages.xy[..stages.count as usize];
                let i = list
                    .iter()
                    .position(|v| *v == [old.0, old.1])
                    .unwrap_or(stages.active as usize - 1);
                let idx = match other {
                    Self::Previous => i.saturating_sub(1),
                    Self::Cycle => (i + 1) % list.len(),
                    _ => (i + 1).min(list.len() - 1),
                };
                (list[idx][0], list[idx][1])
            }
        };
        encode_xy(target.0, target.1)?;
        if !target.0.is_multiple_of(50) || !target.1.is_multiple_of(50) {
            return Err("Choisis un multiple de 50 DPI.".into());
        }
        Ok(target)
    }
}
pub struct LiveDpi {
    endpoint: Endpoint,
    old: (u16, u16),
    target: (u16, u16),
    pending: bool,
}
fn connect(ep: &Endpoint) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String> + '_> {
    Session {
        device: Device::Mouse,
        pid: ep.pid,
        exchange: move |packet: &Packet| ep.exchange(packet),
    }
}
impl LiveDpi {
    pub fn begin(change: DpiChange) -> Result<Self, String> {
        let endpoint = Endpoint::find(Device::Mouse)?.ok_or("Souris introuvable.")?;
        let (old, target) = {
            let s = connect(&endpoint);
            let old = s.dpi()?;
            let stages = if matches!(
                change,
                DpiChange::Next | DpiChange::Previous | DpiChange::Cycle
            ) {
                let mut a = Advanced::default();
                s.query(Advanced::STAGES, &mut a)?;
                Some(a.stages)
            } else {
                None
            };
            (old, change.target(old, stages)?)
        };
        let mut guard = Self {
            endpoint,
            old,
            target,
            pending: false,
        };
        if old != target {
            let s = connect(&guard.endpoint);
            if s.dpi()? != old {
                return Err("Sensibilité modifiée pendant la lecture.".into());
            }
            let encoded = encode_xy(target.0, target.1)?;
            guard.pending = true;
            s.set(4, 5, &encoded)?;
            if s.dpi()? != target {
                return Err("Sensibilité non confirmée. Vérifie les DPI.".into());
            }
        }
        Ok(guard)
    }
    pub fn current(&self) -> (u16, u16) {
        self.target
    }
    pub fn pid(&self) -> u16 {
        self.endpoint.pid
    }

    /// Return the verified DPI on the handle that accepted the temporary change.
    /// Do not rediscover a potentially different mouse to build a status message.
    pub fn finish(mut self) -> Result<(u16, u16), String> {
        if !self.pending {
            // A hold on the existing value never acquired a write lease.
            return connect(&self.endpoint).dpi();
        }
        self.restore()?;
        Ok(self.old)
    }
    pub fn keep(mut self) {
        self.pending = false;
    }
    pub fn restore(&mut self) -> Result<(), String> {
        if self.pending {
            let s = connect(&self.endpoint);
            let now = s.dpi()?;
            if now == self.target {
                s.set(4, 5, &encode_xy(self.old.0, self.old.1)?)?;
                if s.dpi()? != self.old {
                    return Err("Vérifie les DPI après le relâchement.".into());
                }
            } else if now != self.old {
                self.pending = false;
                return Err(
                    "Les DPI ont changé pendant le maintien. Valeur externe conservée.".into(),
                );
            }
            self.pending = false;
        }
        Ok(())
    }
}
impl Drop for LiveDpi {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stage_and_axis_bounds() {
        let st = Some(DpiStages::default());
        assert_eq!(
            DpiChange::Cycle.target((6400, 6400), st).unwrap(),
            (400, 400)
        );
        assert_eq!(
            DpiChange::Previous.target((400, 400), st).unwrap(),
            (400, 400)
        );
        assert_eq!(DpiChange::Next.target((400, 400), st).unwrap(), (800, 800));
        assert_eq!(
            DpiChange::Adjust(-100).target((150, 400), None).unwrap(),
            (100, 300)
        );
        assert!(DpiChange::Set(321).target((100, 100), None).is_err());
    }
}
