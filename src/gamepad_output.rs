//! Optional Xbox 360 output through an existing, enabled ViGEmBus >= 1.17.
//! RustSynapse never provisions, enables or changes a driver. The physical
//! keyboard's HID game controller and other processes' targets are left alone.
//!
//! Wire ABI references (Nefarius, MIT):
//! https://github.com/nefarius/ViGEmClient/blob/master/include/ViGEm/km/BusShared.h
//! https://github.com/nefarius/ViGEmClient/blob/master/include/ViGEm/Common.h
//! https://github.com/nefarius/ViGEmBus/blob/master/sys/busenum.cpp
//! https://github.com/nefarius/ViGEmBus/blob/master/sys/Queue.cpp
use std::{
    io,
    num::NonZeroU32,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_GETIDLIST_DONOTGENERATE,
            CM_GETIDLIST_FILTER_SERVICE, CM_Get_DevNode_Status, CM_Get_Device_ID_List_SizeW,
            CM_Get_Device_ID_ListW, CM_Get_Device_Interface_List_SizeW,
            CM_Get_Device_Interface_ListW, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
            CM_PROB_DISABLED, CM_PROB_DISABLED_SERVICE, CR_BUFFER_SMALL, CR_SUCCESS,
            DN_HAS_PROBLEM, DN_STARTED,
        },
        Foundation::{
            ERROR_INVALID_PARAMETER, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE,
            INVALID_HANDLE_VALUE,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        },
        System::{
            IO::{
                CancelIoEx, DeviceIoControl, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED,
            },
            Threading::{CreateEventW, ResetEvent},
        },
    },
    core::GUID,
};

const BUS: GUID = GUID::from_u128(0x96e42b22_f5e9_42f8_b043_ed0f932f014f);
const ABSENT: &str = "Aucun bus ViGEm actif. La sortie Xbox virtuelle est indisponible.";
const DISABLED: &str =
    "ViGEmBus est désactivé dans Windows. La sortie Xbox virtuelle reste à l’arrêt.";

// CTL_CODE(FILE_DEVICE_BUS_EXTENDER, 0x801 + offset, METHOD_BUFFERED, FILE_WRITE_DATA)
const fn operation(offset: u32) -> u32 {
    (0x2a << 16) | (2 << 14) | ((0x801 + offset) << 2)
}
const PLUG: u32 = operation(0);
const UNPLUG: u32 = operation(1);
const CHECK_VERSION: u32 = operation(2);
const WAIT_READY: u32 = operation(3);
const SUBMIT: u32 = operation(0x201);

fn list(
    size: impl Fn(&mut u32) -> u32,
    read: impl Fn(&mut [u16]) -> u32,
) -> Result<Vec<Vec<u16>>, String> {
    for _ in 0..3 {
        let mut n = 0;
        let result = size(&mut n);
        if result != CR_SUCCESS {
            return Err(format!("Inventaire ViGEmBus indisponible ({result})."));
        }
        if n < 2 {
            return Ok(vec![]);
        }
        if n > 1_048_576 {
            return Err("Inventaire ViGEmBus invalide.".into());
        }
        let mut buf = vec![0; n as usize];
        match read(&mut buf) {
            CR_SUCCESS if buf.last() == Some(&0) => {
                return Ok(buf
                    .split_inclusive(|&c| c == 0)
                    .take_while(|s| s.len() > 1)
                    .map(|s| s.to_vec())
                    .collect());
            }
            CR_BUFFER_SMALL => continue,
            e => {
                return Err(format!(
                    "Lecture de l’inventaire ViGEmBus impossible ({e})."
                ));
            }
        }
    }
    Err("Périphériques en cours de connexion. Réessaie dans un instant.".into())
}

fn bus_path() -> Result<Vec<u16>, String> {
    let service: Vec<_> = "ViGEmBus\0".encode_utf16().collect();
    // Without DONOTGENERATE, filtering by service can create a device node.
    let flags = CM_GETIDLIST_FILTER_SERVICE | CM_GETIDLIST_DONOTGENERATE;
    // SAFETY: service is nul-terminated. Both cfgmgr32 lengths count UTF-16
    // units. list() allocates the checked length and preserves terminators.
    let instances = list(
        |n| unsafe { CM_Get_Device_ID_List_SizeW(n, service.as_ptr(), flags) },
        |v| unsafe {
            CM_Get_Device_ID_ListW(service.as_ptr(), v.as_mut_ptr(), v.len() as u32, flags)
        },
    )?;
    let mut reason = ABSENT.to_owned();
    let mut paths = Vec::new();
    for instance in instances {
        let (mut node, mut state, mut problem) = (0, 0, 0);
        // SAFETY: use a present devnode only. No configuration or control call.
        if unsafe { CM_Locate_DevNodeW(&mut node, instance.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) }
            != CR_SUCCESS
            || unsafe { CM_Get_DevNode_Status(&mut state, &mut problem, node, 0) } != CR_SUCCESS
        {
            continue;
        }
        if state & DN_HAS_PROBLEM != 0 {
            reason = match problem {
                CM_PROB_DISABLED | CM_PROB_DISABLED_SERVICE => DISABLED.into(),
                code => format!("ViGEmBus indisponible dans Windows (code {code})."),
            };
            continue;
        }
        if state & DN_STARTED == 0 {
            continue;
        }
        let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        // SAFETY: instance belongs to this service and is nul-terminated.
        // Only use a present bus interface registered to the same instance.
        paths.extend(list(
            |n| unsafe { CM_Get_Device_Interface_List_SizeW(n, &BUS, instance.as_ptr(), present) },
            |v| unsafe {
                CM_Get_Device_Interface_ListW(
                    &BUS,
                    instance.as_ptr(),
                    v.as_mut_ptr(),
                    v.len() as u32,
                    present,
                )
            },
        )?);
    }
    if paths.len() > 1 {
        return Err("Plusieurs bus ViGEm détectés. Aucune manette créée.".into());
    }
    paths.pop().ok_or(reason)
}

/// Read-only availability check. No bus handle or virtual controller is opened.
pub(crate) fn status() -> Result<(), String> {
    bus_path().map(drop)
}

struct Connection {
    file: OwnedHandle,
    event: OwnedHandle,
}
impl Connection {
    fn open(path: &[u16]) -> io::Result<Self> {
        if path.last() != Some(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: the path is the nul-terminated Windows interface path above.
        // The private manual-reset event and file each have a single owner.
        unsafe {
            let raw = CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            );
            if raw == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let file = OwnedHandle::from_raw_handle(raw);
            let event = CreateEventW(null(), 1, 0, null());
            if event.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                file,
                event: OwnedHandle::from_raw_handle(event),
            })
        }
    }

    fn send(&mut self, code: u32, data: &[u8]) -> io::Result<()> {
        let file = self.file.as_raw_handle();
        let event = self.event.as_raw_handle();
        let mut request = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut bytes = 0;
        let timeout = if code == WAIT_READY { 5000 } else { 750 };
        // SAFETY: &mut self serializes requests. Every packet is a fixed,
        // initialized input buffer. The event, packet and OVERLAPPED outlive
        // completion, even if cancellation races with the driver's response.
        unsafe {
            if ResetEvent(event) == 0 {
                return Err(io::Error::last_os_error());
            }
            if DeviceIoControl(
                file,
                code,
                data.as_ptr().cast(),
                data.len() as u32,
                null_mut(),
                0,
                &mut bytes,
                &mut request,
            ) != 0
            {
                return Ok(());
            }
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(err);
            }
            if GetOverlappedResultEx(file, &request, &mut bytes, timeout, 0) != 0 {
                return Ok(());
            }
            let err = io::Error::last_os_error();
            // Cancel and drain even after a failed wait. CancelIoEx alone
            // does not guarantee that the request has finished.
            CancelIoEx(file, &request);
            if GetOverlappedResult(file, &request, &mut bytes, 1) != 0 {
                return Ok(());
            }
            Err(err)
        }
    }
}

fn command(value: u32) -> [u8; 8] {
    let mut data = [0; 8];
    data[..4].copy_from_slice(&8u32.to_le_bytes());
    data[4..].copy_from_slice(&value.to_le_bytes());
    data
}

fn plugin(serial: NonZeroU32) -> [u8; 16] {
    // Xbox360Wired=0. Zero VID/PID selects the driver's normal Xbox identity.
    let mut data = [0; 16];
    data[..4].copy_from_slice(&16u32.to_le_bytes());
    data[4..8].copy_from_slice(&serial.get().to_le_bytes());
    data
}
fn report(serial: NonZeroU32, x: i16, y: i16, lt: u8, rt: u8, buttons: u16) -> [u8; 20] {
    let mut data = [0; 20];
    data[..4].copy_from_slice(&20u32.to_le_bytes());
    data[4..8].copy_from_slice(&serial.get().to_le_bytes());
    // Limit to documented XINPUT_GAMEPAD buttons. No Guide or reserved bit.
    data[8..10].copy_from_slice(&(buttons & 0xf3ff).to_le_bytes());
    data[10] = lt;
    data[11] = rt;
    data[12..14].copy_from_slice(&x.to_le_bytes());
    data[14..16].copy_from_slice(&y.to_le_bytes());
    data
}

/// One target on a private bus file. Closing the file also signals the
/// driver's per-session cleanup. Serial 0 would remove all targets, so it
/// is unrepresentable here.
pub(crate) struct Gamepad {
    connection: Connection,
    serial: NonZeroU32,
    ready: bool,
}
impl Gamepad {
    /// Call from a worker only after the user starts controller output.
    pub(crate) fn connect() -> Result<Self, String> {
        let mut connection = Connection::open(&bus_path()?)
            .map_err(|e| format!("Ouverture de ViGEmBus impossible. {e}"))?;
        connection
            .send(CHECK_VERSION, &command(1))
            .map_err(|e| format!("Version ViGEmBus incompatible. {e}"))?;
        // A duplicate serial returns ERROR_INVALID_PARAMETER. The driver
        // refuses the plug; never send an unplug for an unclaimed serial.
        for n in 1..=16 {
            let serial = NonZeroU32::new(n).expect("positive serial");
            match connection.send(PLUG, &plugin(serial)) {
                Err(e) if e.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) => continue,
                Err(e) => return Err(format!("Création de la manette impossible. {e}")),
                Ok(()) => {}
            }
            let mut pad = Self {
                connection,
                serial,
                ready: false,
            };
            pad.connection
                .send(WAIT_READY, &command(serial.get()))
                .map_err(|e| format!("La manette Xbox ne répond pas. {e}"))?;
            pad.ready = true;
            pad.neutral()?;
            return Ok(pad);
        }
        Err("Aucun emplacement libre pour la manette Xbox.".into())
    }

    /// Left stick, positive X right and positive Y up. Both triggers are
    /// independent. Drop this object immediately on input loss or error.
    pub(crate) fn update(
        &mut self,
        x: i16,
        y: i16,
        lt: u8,
        rt: u8,
        buttons: u16,
    ) -> Result<(), String> {
        self.connection
            .send(SUBMIT, &report(self.serial, x, y, lt, rt, buttons))
            .map_err(|e| format!("Manette Xbox indisponible. {e}"))
    }
    pub(crate) fn neutral(&mut self) -> Result<(), String> {
        self.update(0, 0, 0, 0, 0)
    }
}
impl Drop for Gamepad {
    fn drop(&mut self) {
        if self.ready {
            let _ = self.neutral();
        }
        let _ = self.connection.send(UNPLUG, &command(self.serial.get()));
    }
}

// Windows SDK xinput.h. Capabilities are 20 bytes (type, subtype,
// flags, gamepad and vibration). The state contains a 4-byte sequence
// number followed by the 12-byte XINPUT_GAMEPAD. No vibration calls.
#[repr(C)]
#[derive(Default)]
struct XState {
    packet: u32,
    gamepad: [u8; 12],
}

#[link(name = "xinput")]
unsafe extern "system" {
    fn XInputGetCapabilities(index: u32, flags: u32, caps: *mut [u32; 5]) -> u32;
    fn XInputGetState(index: u32, state: *mut XState) -> u32;
}

fn occupied() -> Result<u8, String> {
    use windows_sys::Win32::Foundation::{ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS};
    let mut mask = 0;
    for index in 0..4 {
        let mut caps = [0; 5];
        // SAFETY: provide an aligned XINPUT_CAPABILITIES-sized output buffer.
        // Query presence only, never ask existing controllers for inputs.
        match unsafe { XInputGetCapabilities(index, 0, &mut caps) } {
            ERROR_SUCCESS => mask |= 1 << index,
            ERROR_DEVICE_NOT_CONNECTED => (),
            _ => return Err("Inventaire XInput indisponible.".into()),
        }
    }
    Ok(mask)
}

fn new_index(before: u8, current: u8) -> Result<Option<u32>, String> {
    let added = current & !before;
    if current & before != before || added.count_ones() > 1 {
        return Err("La liste des manettes a changé durant le test.".into());
    }
    Ok((added != 0).then(|| added.trailing_zeros()))
}

fn check_added(before: u8) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{ERROR_DEVICE_NOT_CONNECTED, ERROR_SUCCESS};
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    while std::time::Instant::now() < deadline {
        if let Some(index) = new_index(before, occupied()?)? {
            let mut state = XState::default();
            // SAFETY: only the new slot in 0..4 is queried. The local
            // XINPUT_STATE is never exported, saved, or logged.
            match unsafe { XInputGetState(index, &mut state) } {
                ERROR_SUCCESS if state.gamepad == [0; 12] => return Ok(()),
                ERROR_SUCCESS => return Err("La nouvelle manette n’est pas au neutre.".into()),
                ERROR_DEVICE_NOT_CONNECTED => (),
                _ => return Err("Lecture de la nouvelle manette impossible.".into()),
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    Err("XInput n’a pas confirmé l’arrivée de la manette.".into())
}

fn check_removed(before: u8) -> Result<(), String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut matches = 0;
    while std::time::Instant::now() < deadline {
        if occupied() == Ok(before) {
            matches += 1;
            if matches >= 4 {
                return Ok(());
            }
        } else {
            matches = 0;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("Retour à la liste XInput initiale non confirmé.".into())
}

/// A temporary, explicitly confirmed output check. No real keyboard data
/// or active stick/button report is used. Even an unsuccessful handshake
/// drops its private bus file before the final presence check.
pub(crate) fn verify_neutral() -> Result<(), String> {
    if crate::worker::rocket_league() {
        return Err("Vérification suspendue pour Rocket League.".into());
    }
    status()?;
    let before = occupied()?;
    if before == 0x0f {
        return Err("Aucun emplacement XInput libre.".into());
    }
    let result = Gamepad::connect().and_then(|pad| {
        let result = check_added(before);
        drop(pad);
        result
    });
    let cleanup = check_removed(before);
    match (result, cleanup) {
        (Ok(()), r) => r,
        (Err(reason), Ok(())) => Err(format!("{reason} Liste XInput initiale rétablie.")),
        (Err(reason), Err(cleanup)) => Err(format!("{reason} {cleanup}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn xinput_layout_and_only_one_new_slot() {
        assert_eq!(size_of::<XState>(), 16);
        assert_eq!(std::mem::offset_of!(XState, gamepad), 4);
        assert_eq!(size_of::<[u32; 5]>(), 20);
        assert_eq!(new_index(0b0101, 0b0101), Ok(None));
        assert_eq!(new_index(0b0101, 0b1101), Ok(Some(3)));
        assert!(new_index(0b0101, 0b1011).is_err());
        assert!(new_index(0b0001, 0b1101).is_err());
    }
    #[test]
    fn wire_layout_matches_vigem_xusb() {
        assert_eq!(CHECK_VERSION, 0x002aa00c);
        assert_eq!(WAIT_READY, 0x002aa010);
        assert_eq!(SUBMIT, 0x002aa808);
        assert_eq!(command(1), [8, 0, 0, 0, 1, 0, 0, 0]);
        let id = NonZeroU32::new(4).unwrap();
        assert_eq!(
            plugin(id),
            [16, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(
            report(id, i16::MIN, i16::MAX, 0, 255, 0xffff),
            [
                20, 0, 0, 0, 4, 0, 0, 0, 255, 243, 0, 255, 0, 128, 255, 127, 0, 0, 0, 0
            ]
        );
        let neutral = report(id, 0, 0, 0, 0, 0);
        assert_eq!(neutral[8..], [0; 12]);
    }

    #[test]
    fn inventory_race_retries_and_keeps_paths_terminated() {
        use std::cell::Cell;
        let retry = Cell::new(true);
        let got = list(
            |len| {
                *len = 5;
                CR_SUCCESS
            },
            |buf| {
                if retry.replace(false) {
                    return CR_BUFFER_SMALL;
                }
                buf.copy_from_slice(&[65, 0, 66, 0, 0]);
                CR_SUCCESS
            },
        )
        .unwrap();
        assert_eq!(got, [vec![65, 0], vec![66, 0]]);
    }
}
