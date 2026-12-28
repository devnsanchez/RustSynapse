//! Temporary frames on full-size DeathStalker V2 Pro and Huntsman V3 Pro.
//! Reference: OpenSynapse 11bd494e2ae88a85f68acab33d2946f093cef8df, A1mAssist,
//! AGPL-3.0-only. Devices/RazerHid/keyboards.json entries 0292, 0290 and 02A6,
//! Protocols/RazerHidLightingProtocol.cs (CreateExtended, SetCustomRow) and
//! Devices/RazerHidDeviceService.LightingFrames.cs (SetCustomFrameAsync).
use super::{Device, Endpoint, Packet, Session};
use crate::studio::{COLS, Scene};

/// One confirmed frame, without retaining a handle or changing brightness.
pub fn apply_studio(scene: &Scene) -> Result<(), String> {
    StudioStream::start(scene).map(drop)
}

/// One live keyboard handle. No background thread, automatic reopen or retry.
/// Dropping the stream closes this handle without sending any further commands.
pub struct StudioStream {
    endpoint: Endpoint,
    original: Option<Original>,
}

// Only replay effects whose complete parameters we can reproduce. Never
// replay opaque bytes from an input report, change brightness or reopen HID.
struct Original {
    args: Vec<u8>,
    brightness: u8,
}

impl Original {
    fn capture<F: Fn(&Packet) -> Result<Vec<u8>, String>>(
        keyboard: &Session<F>,
    ) -> Result<Option<Self>, String> {
        let data = keyboard.led(0x82, 80, 6)?;
        let (Some(effect), color) = keyboard.decode_effect(&data)? else {
            return Ok(None);
        };
        let args = super::effect_args_for_pid(keyboard.pid, effect, color.unwrap_or_default())?;
        // GET sometimes echoes zero for the storage selector. The rest of
        // the command, including variant, speed and color count, must match.
        if !data[1..].starts_with(&args[1..]) {
            return Ok(None);
        }
        Ok(Some(Self {
            args,
            brightness: keyboard.led(0x84, 3, 3)?[2],
        }))
    }

    fn restore<F: Fn(&Packet) -> Result<Vec<u8>, String>>(
        &self,
        keyboard: &Session<F>,
    ) -> Result<(), String> {
        let before = keyboard.led(0x82, 80, 6)?;
        if before[2] != 8 && !before[1..].starts_with(&self.args[1..]) {
            return Err(
                "L’éclairage a changé depuis le lancement. Le nouvel effet est conservé.".into(),
            );
        }
        // Some keyboards report the stored effect even while showing
        // volatile frames. Explicitly select it again when stopping.
        keyboard.set(15, 2, &self.args)?;
        let after = keyboard.led(0x82, 80, 6)?;
        if !after[1..].starts_with(&self.args[1..])
            || keyboard.led(0x84, 3, 3)?[2] != self.brightness
        {
            return Err(
                "Restauration à vérifier. L’effet ou la luminosité diffère après relecture.".into(),
            );
        }
        Ok(())
    }
}

impl StudioStream {
    pub fn start(scene: &Scene) -> Result<Self, String> {
        scene.validate()?;
        let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
        let stream = Self {
            endpoint,
            original: None,
        };
        stream.send(scene, true)?;
        Ok(stream)
    }

    /// Capture the current hardware effect on the same connection as the
    /// volatile stream. A failed GET aborts before the first write.
    pub fn animate(scene: &Scene, pid: u16) -> Result<Self, String> {
        Self::begin(scene, pid, false)
    }
    pub fn reversible(scene: &Scene, pid: u16) -> Result<Self, String> {
        Self::begin(scene, pid, true)
    }
    fn begin(scene: &Scene, pid: u16, require_backup: bool) -> Result<Self, String> {
        scene.validate()?;
        let endpoint = Endpoint::find(Device::Keyboard)?.ok_or("Clavier déconnecté.")?;
        if endpoint.pid != pid {
            return Err("Le clavier a changé. Actualise les appareils.".into());
        }
        let mut stream = Self {
            endpoint,
            original: None,
        };
        let original = Original::capture(&stream.keyboard())?;
        if require_backup && original.is_none() {
            return Err("Effet initial impossible à restituer. Essai annulé.".into());
        }
        stream.original = original;
        if let Err(e) = stream.send(scene, true) {
            return Err(stream.after_interruption(e));
        }
        Ok(stream)
    }

    /// On a failed frame, do not resend any rows. Only an independently
    /// confirmed built-in effect can be restored using the original handle.
    pub fn after_interruption(self, reason: String) -> String {
        match self
            .original
            .as_ref()
            .map(|original| original.restore(&self.keyboard()))
        {
            Some(Ok(())) => format!("Animation interrompue. Effet précédent rétabli. {reason}"),
            Some(Err(e)) => format!("{reason} Restauration non confirmée. {e}"),
            None => format!("{reason} Vérifie l’éclairage du clavier."),
        }
    }

    pub fn finish(self, fallback: &Scene) -> Result<String, String> {
        if let Some(original) = &self.original {
            original.restore(&self.keyboard())?;
            Ok("Animation arrêtée. Effet précédent rétabli et luminosité vérifiée.".into())
        } else {
            self.frame(fallback)?;
            Ok("Effet précédent non reproductible. Scène fixe du Studio envoyée.".into())
        }
    }

    /// Subsequent frames use the original handle and send only volatile RGB
    /// rows. A disconnected device will fail instead of targeting its replacement.
    pub fn frame(&self, scene: &Scene) -> Result<(), String> {
        self.send(scene, false)
    }

    fn send(&self, scene: &Scene, first: bool) -> Result<(), String> {
        transmit(&self.keyboard(), scene, first)
    }
    fn keyboard(&self) -> Session<impl Fn(&Packet) -> Result<Vec<u8>, String> + '_> {
        Session {
            device: Device::Keyboard,
            pid: self.endpoint.pid,
            exchange: |p: &Packet| self.endpoint.exchange(p),
        }
    }
}

fn transmit<F: Fn(&Packet) -> Result<Vec<u8>, String>>(
    keyboard: &Session<F>,
    scene: &Scene,
    first: bool,
) -> Result<(), String> {
    let frame = scene.frame()?;
    if keyboard.device != Device::Keyboard || !matches!(keyboard.pid, 0x0290 | 0x0292 | 0x02a6) {
        return Err("La scène requiert un clavier 6 × 22 compatible.".into());
    }
    // A receiver may be present while its keyboard is asleep. Check that the
    // backlight zone replies before the first SET. Session::set waits for the
    // acknowledgement of each row and never retries a failed write.
    if first {
        keyboard.brightness()?;
        // 0F:02, temporary storage, all regions, extended custom effect 08.
        let mut selector = [0; 12];
        selector[2] = 8;
        keyboard.set(0x0f, 0x02, &selector)?;
    }
    for (row, pixels) in frame.as_chunks::<COLS>().0.iter().enumerate() {
        // 0F:03, 0x47 bytes: two reserved bytes, row, first/last column, RGB.
        let mut data = [0; 5 + 3 * COLS];
        data[2] = row as u8;
        data[4] = (COLS - 1) as u8;
        for (dst, rgb) in data[5..].as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
            dst.copy_from_slice(rgb);
        }
        keyboard.set(0x0f, 0x03, &data).map_err(|why| {
            format!(
                "Envoi interrompu à la ligne {}. Scène partielle possible. {why}",
                row + 1
            )
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::{CELLS, Fill, ROWS};
    use std::cell::{Cell, RefCell};

    #[test]
    fn selector_precedes_six_complete_rgb_rows_on_both_connections() {
        let mut scene = Scene::default();
        let mut selected = [false; CELLS];
        selected[2 * COLS + 3] = true;
        scene.layers[2].paint(&selected, Fill::Solid, [0x42, 0x21, 0xac], [0; 3]);
        for pid in [0x0290, 0x0292, 0x02a6] {
            let packets = RefCell::new(Vec::new());
            let keyboard = Session {
                device: Device::Keyboard,
                pid,
                exchange: |p: &Packet| {
                    packets.borrow_mut().push(*p);
                    Ok(vec![1, 5, 128])
                },
            };
            transmit(&keyboard, &scene, true).unwrap();
            let packets = packets.borrow();
            assert_eq!(packets.len(), 2 + ROWS);
            assert_eq!(&packets[0][6..11], &[3, 15, 0x84, 1, 5]);
            assert_eq!(
                &packets[1][6..21],
                &[12, 15, 2, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]
            );
            for (row, p) in packets[2..].iter().enumerate() {
                assert_eq!(&p[6..14], &[71, 15, 3, 0, 0, row as u8, 0, 21]);
                assert_eq!(p[2] & 0x80, if pid == 0x0290 { 0x80 } else { 0 });
                assert_eq!(p[89], super::super::checksum(p));
                assert_eq!(
                    &p[14..80],
                    scene.frame().unwrap()[row * COLS..(row + 1) * COLS].as_flattened()
                );
                assert_eq!(&p[80..89], &[0; 9]);
            }
            assert_eq!(&packets[4][23..26], &[0x42, 0x21, 0xac]);
        }
    }

    #[test]
    fn stream_selects_once_then_only_transmits_temporary_rows() {
        let packets = RefCell::new(Vec::new());
        let failed = Cell::new(false);
        let keyboard = Session {
            device: Device::Keyboard,
            pid: 0x02a6,
            exchange: |p: &Packet| {
                packets.borrow_mut().push(*p);
                if failed.get() {
                    return Err("Clavier déconnecté.".into());
                }
                Ok(vec![1, 5, 255])
            },
        };
        let mut scene = Scene::default();
        transmit(&keyboard, &scene, true).unwrap();
        for color in [[10, 90, 120], [223, 53, 202]] {
            scene.layers[2].paint(&[true; CELLS], Fill::Solid, color, [0; 3]);
            transmit(&keyboard, &scene, false).unwrap();
            for (row, packet) in packets
                .borrow()
                .last_chunk::<ROWS>()
                .unwrap()
                .iter()
                .enumerate()
            {
                assert_eq!(&packet[6..14], &[71, 15, 3, 0, 0, row as u8, 0, 21]);
                assert!(
                    packet[14..80]
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .all(|c| *c == color)
                );
            }
        }
        assert_eq!(packets.borrow().len(), 2 + 3 * ROWS);
        scene.layers[2].opacity = 101;
        assert!(transmit(&keyboard, &scene, false).is_err());
        assert_eq!(packets.borrow().len(), 2 + 3 * ROWS);
        scene.layers[2].opacity = 100;
        failed.set(true);
        assert!(transmit(&keyboard, &scene, false).is_err());
        assert_eq!(packets.borrow().len(), 3 + 3 * ROWS);
    }

    #[test]
    fn wrong_target_or_invalid_scene_never_opens_a_transaction() {
        for pid in [0x007d, 0x0298] {
            let session = Session {
                device: Device::Keyboard,
                pid,
                exchange: |_: &Packet| panic!("unexpected I/O"),
            };
            assert!(transmit(&session, &Scene::default(), true).is_err());
        }
        let mut scene = Scene::default();
        scene.layers[0].opacity = 200;
        let session = Session {
            device: Device::Keyboard,
            pid: 0x0292,
            exchange: |_: &Packet| panic!("unexpected I/O"),
        };
        assert!(transmit(&session, &scene, true).is_err());
    }

    #[test]
    fn failed_preflight_selector_or_row_stops_the_sequence_immediately() {
        for fail in 0..8 {
            let count = Cell::new(0);
            let session = Session {
                device: Device::Keyboard,
                pid: 0x0292,
                exchange: |_: &Packet| {
                    let n = count.get();
                    count.set(n + 1);
                    if n == fail {
                        Err("Échec simulé".into())
                    } else {
                        Ok(vec![1, 5, 160])
                    }
                },
            };
            assert!(transmit(&session, &Scene::default(), true).is_err());
            assert_eq!(count.get(), fail + 1);
        }
    }
}

#[cfg(test)]
mod restoration {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn exact_registered_effect_is_restored_and_brightness_never_written() {
        for effect in [
            crate::Effect::Static,
            crate::Effect::Spectrum,
            crate::Effect::WaveLeft,
            crate::Effect::Breathing,
            crate::Effect::Off,
            crate::Effect::Reactive(2),
        ] {
            let original =
                super::super::effect_args_for_pid(0x02a6, effect, [36, 142, 31]).unwrap();
            let state = RefCell::new(original.clone());
            let writes = Cell::new(0);
            let session = Session {
                device: Device::Keyboard,
                pid: 0x02a6,
                exchange: |packet: &Packet| {
                    assert_eq!(packet[7], 15);
                    match packet[8] {
                        0x82 => Ok(state.borrow().clone()),
                        0x84 => Ok(vec![1, 5, 193]),
                        0x02 => {
                            writes.set(writes.get() + 1);
                            *state.borrow_mut() = packet[9..9 + packet[6] as usize].to_vec();
                            Ok(vec![])
                        }
                        _ => panic!("unexpected command"),
                    }
                },
            };
            let saved = Original::capture(&session).unwrap().unwrap();
            *state.borrow_mut() = vec![0, 5, 8, 0, 0, 0];
            saved.restore(&session).unwrap();
            assert_eq!(writes.get(), 1);
            assert_eq!(*state.borrow(), original);
            *state.borrow_mut() = vec![1, 5, 1, 0, 0, 1, 222, 21, 6];
            assert!(saved.restore(&session).is_err());
            assert_eq!(writes.get(), 1);
        }
    }

    #[test]
    fn nonstandard_custom_incomplete_or_unreadable_data_is_never_replayed() {
        for bytes in [
            vec![1, 5, 4, 1, 1, 0],
            vec![1, 5, 8, 0, 0, 0],
            vec![1, 5, 1, 0, 0, 1],
            vec![1, 4, 0, 0, 0, 0],
        ] {
            let session = Session {
                device: Device::Keyboard,
                pid: 0x02a6,
                exchange: |packet: &Packet| {
                    assert_eq!(packet[8], 0x82);
                    Ok(bytes.clone())
                },
            };
            assert!(!matches!(Original::capture(&session), Ok(Some(_))));
        }
    }
}
