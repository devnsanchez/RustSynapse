//! Native analog depth input for the original Huntsman V3 Pro (1532:02A6).
//! Probe reads HID metadata and GETs only. No driver mode changes, no keyboard
//! input collections, no serials, no paths and no input data in the diagnostic.
//! Sources: OpenSynapse RazerAnalogKeyProtocol.cs (02:AA), calamity-inc/Soup
//! soup/AnalogueKeyboard.cpp (02A6 vendor report 11, 15 three-byte entries).
use super::*;
use crate::hardware::{inventory, windows};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Devices::HumanInterfaceDevice::*,
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
};

const DEPTH_ID: u8 = 11;

#[derive(Debug, Serialize)]
pub struct Probe {
    pub device_mode: Result<Vec<u8>, String>,
    pub analog_mode: Result<u8, String>,
    pub inputs: Vec<Input>,
}

#[derive(Debug, Serialize)]
pub struct Input {
    pub usage_page: u16,
    pub usage: u16,
    pub length: u16,
    pub depth_fields: Vec<(u16, u16)>,
    pub depth_buttons: u16,
    pub feature_length: u16,
    pub reports: Vec<u8>,
}

fn keyboard() -> Result<Endpoint, String> {
    Endpoint::find(Device::Keyboard)?
        .filter(|ep| ep.pid == PID)
        .ok_or("Huntsman V3 Pro 02A6 déconnecté.".into())
}

fn input_caps(handle: &OwnedHandle) -> Option<Input> {
    let raw = handle.as_raw_handle();
    let mut attrs = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    let mut data = 0;
    // SAFETY: the live device handle is borrowed throughout. The preparsed
    // descriptor is released exactly once, including on malformed caps.
    unsafe {
        if !HidD_GetAttributes(raw, &mut attrs)
            || attrs.VendorID != 0x1532
            || attrs.ProductID != PID
            || !HidD_GetPreparsedData(raw, &mut data)
        {
            return None;
        }
    }
    let result = (|| {
        let mut caps = HIDP_CAPS::default();
        // SAFETY: data remains owned until the end of this closure.
        if unsafe { HidP_GetCaps(data, &mut caps) } != HIDP_STATUS_SUCCESS
            || caps.InputReportByteLength == 0
        {
            return None;
        }
        let mut nv = caps.NumberInputValueCaps;
        let mut nb = caps.NumberInputButtonCaps;
        let mut values = vec![HIDP_VALUE_CAPS::default(); nv as usize];
        let mut buttons = vec![HIDP_BUTTON_CAPS::default(); nb as usize];
        // SAFETY: the buffers are sized from their respective caps counts.
        if nv != 0
            && unsafe { HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut nv, data) }
                != HIDP_STATUS_SUCCESS
        {
            return None;
        }
        if nb != 0
            && unsafe { HidP_GetButtonCaps(HidP_Input, buttons.as_mut_ptr(), &mut nb, data) }
                != HIDP_STATUS_SUCCESS
        {
            return None;
        }
        values.truncate(nv as usize);
        buttons.truncate(nb as usize);
        let mut reports = values
            .iter()
            .map(|v| v.ReportID)
            .chain(buttons.iter().map(|v| v.ReportID))
            .collect::<Vec<_>>();
        reports.sort_unstable();
        reports.dedup();
        Some(Input {
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            length: caps.InputReportByteLength,
            depth_fields: values
                .iter()
                .filter(|v| v.ReportID == DEPTH_ID)
                .map(|v| (v.BitSize, v.ReportCount))
                .collect(),
            depth_buttons: buttons
                .iter()
                .filter(|b| b.ReportID == DEPTH_ID)
                .map(|b| b.ReportCount)
                .fold(0, u16::saturating_add),
            feature_length: caps.FeatureReportByteLength,
            reports,
        })
    })();
    // SAFETY: successfully acquired above, no remaining references.
    unsafe { HidD_FreePreparsedData(data) };
    result
}

fn open(path: &[u16], access: u32, flags: u32) -> Option<OwnedHandle> {
    if path.last() != Some(&0) {
        return None;
    }
    // SAFETY: NUL-terminated path; new handle owned by the returned object.
    unsafe {
        let raw = CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            flags,
            null_mut(),
        );
        (raw != INVALID_HANDLE_VALUE).then(|| OwnedHandle::from_raw_handle(raw))
    }
}

fn inputs() -> Result<Vec<(Vec<u16>, Input)>, String> {
    let mut list = Vec::new();
    for path in windows::paths()?.split_inclusive(|&v| v == 0) {
        if inventory::hid_product(&String::from_utf16_lossy(path).to_ascii_lowercase()) == Some(PID)
            && let Some(handle) = open(path, 0, 0)
            && let Some(input) = input_caps(&handle)
        {
            list.push((path.to_vec(), input));
        }
    }
    Ok(list)
}

/// Inventory only, without opening a feature-report session.
pub fn present() -> Result<bool, String> {
    Ok(windows::paths()?.split_inclusive(|&v| v == 0).any(|p| {
        inventory::hid_product(&String::from_utf16_lossy(p).to_ascii_lowercase()) == Some(PID)
    }))
}
pub fn probe() -> Result<Probe, String> {
    let io = session(Device::Keyboard, keyboard()?);
    // StandardProtocol.GetDeviceMode requests two bytes. ParseDeviceMode
    // consumes only the first. Preserve the observed length on 02A6.
    let device_mode = io.get(0, 0x84, 2, &[], 1).and_then(|b| match b.len() {
        1 | 2 => Ok(b),
        _ => Err("Mode clavier inattendu.".into()),
    });
    let analog_mode = io
        .get(2, 0xaa, 1, &[0], 1)
        .and_then(|b| match b.as_slice() {
            [mode] => Ok(*mode),
            _ => Err("Mode analogique inattendu.".into()),
        });
    Ok(Probe {
        device_mode,
        analog_mode,
        inputs: inputs()?.into_iter().map(|(_, data)| data).collect(),
    })
}

use std::time::Duration;
use windows_sys::Win32::{
    Foundation::{
        ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, GENERIC_READ, GetLastError,
        WAIT_TIMEOUT,
    },
    Storage::FileSystem::{FILE_FLAG_OVERLAPPED, ReadFile},
    System::{
        IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
        Threading::{CreateEventW, ResetEvent},
    },
};

// USB descriptor confirmed on 1532:02A6 interface 1 (openrazer issue 2229).
// It has its own TLC (Generic Desktop / undefined), apart from keyboard and
// gamepad collections. Never open either of those for input.
const REPORT_SIZE: usize = 48;
const MAX_CHANNELS: usize = 15;
impl Input {
    fn depth(&self) -> bool {
        self.usage_page == 1
            && self.usage == 0
            && self.length as usize == REPORT_SIZE
            && self.reports == [DEPTH_ID]
    }
}

fn channels(ids: &[u8]) -> Result<(), String> {
    if ids.is_empty()
        || ids.len() > MAX_CHANNELS
        || ids
            .iter()
            .enumerate()
            .any(|(i, &id)| !clean_id(id) || ids[..i].contains(&id))
    {
        return Err("Choisis de 1 à 15 touches analogiques distinctes, hors Fn.".into());
    }
    Ok(())
}

// The original 02A6 does NOT use the 02D1's count byte. Abbytech's
// razer-analog-keyboard HIDDecoder.java uses firmware id + big-endian u16
// until id 0. Report 11 contains up to 15 entries and two reserved bytes.
// Discard other channels immediately. No timestamps, key events or history.
fn decode(report: &[u8], ids: &[u8]) -> Result<Vec<u16>, String> {
    if report.len() != REPORT_SIZE || report[0] != DEPTH_ID {
        return Err("Rapport analogique du Huntsman non reconnu.".into());
    }
    let mut values = vec![0; ids.len()];
    let mut mask = 0u16;
    for &[id, high, low] in report[1..46].as_chunks::<3>().0 {
        if id == 0 {
            break;
        }
        if let Some(i) = ids.iter().position(|&selected| selected == id) {
            if mask & (1 << i) != 0 {
                return Err("Canal analogique en double.".into());
            }
            mask |= 1 << i;
            values[i] = u16::from_be_bytes([high, low]);
        }
    }
    Ok(values)
}

/// Passive, opt-in reader. The device mode is never changed. Driver mode 3
/// can stop ordinary typing on 02A6 and must not be used to force a stream.
pub struct Stream {
    input: OwnedHandle,
    event: OwnedHandle,
    ids: Vec<u8>,
}
impl Stream {
    pub fn start(ids: &[u8]) -> Result<Self, String> {
        channels(ids)?;
        // Validate that there is exactly one compatible physical keyboard.
        let _keyboard = keyboard()?;
        let mut available = inputs()?.into_iter().filter(|(_, caps)| caps.depth());
        let (path, _) = available
            .next()
            .ok_or("Canal 0x0B du Huntsman non détecté.")?;
        if available.next().is_some() {
            return Err("Plusieurs canaux analogiques. Connexion refusée.".into());
        }
        let input = open(&path, GENERIC_READ, FILE_FLAG_OVERLAPPED)
            .ok_or("Lecture du capteur du Huntsman indisponible.")?;
        if !input_caps(&input).is_some_and(|caps| caps.depth()) {
            return Err("Le canal analogique a changé pendant la connexion.".into());
        }
        // SAFETY: unnamed manual-reset event. No external handle is inherited.
        let raw = unsafe { CreateEventW(null(), 1, 0, null()) };
        if raw.is_null() {
            return Err("Événement de lecture analogique indisponible.".into());
        }
        // SAFETY: fresh event handle above has one owner.
        let event = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok(Self {
            input,
            event,
            ids: ids.to_vec(),
        })
    }

    /// Return raw depths in selection order (0..65535 over nominal 4 mm).
    /// A valid report represents a complete snapshot. None means no new
    /// report by the deadline, never a fabricated press or release.
    pub fn poll(&mut self, timeout: Duration) -> Result<Option<Vec<u16>>, String> {
        let file = self.input.as_raw_handle();
        let event = self.event.as_raw_handle();
        let mut report = [0u8; REPORT_SIZE];
        let mut done = 0u32;
        let mut request = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let request_ptr = &raw mut request;
        let wait = timeout.as_millis().min(1000) as u32;
        // SAFETY: one outstanding read per handle. Both OVERLAPPED and buffer
        // live through completion. A cancelled operation must be drained before
        // returning even when CancelIoEx reports that completion won the race.
        unsafe {
            if ResetEvent(event) == 0 {
                return Err("Réinitialisation du capteur impossible.".into());
            }
            if ReadFile(
                file,
                report.as_mut_ptr(),
                REPORT_SIZE as u32,
                null_mut(),
                request_ptr,
            ) == 0
                && GetLastError() != ERROR_IO_PENDING
            {
                return Err("Capteur analogique déconnecté ou indisponible.".into());
            }
            if GetOverlappedResultEx(file, request_ptr, &mut done, wait, 0) == 0 {
                let status = GetLastError();
                CancelIoEx(file, request_ptr);
                if GetOverlappedResult(file, request_ptr, &mut done, 1) == 0 {
                    let final_status = GetLastError();
                    if matches!(status, WAIT_TIMEOUT | ERROR_IO_INCOMPLETE)
                        && final_status == ERROR_OPERATION_ABORTED
                    {
                        return Ok(None);
                    }
                    return Err(format!("Lecture analogique interrompue ({final_status})."));
                }
            }
        }
        if done != REPORT_SIZE as u32 {
            return Err("Rapport de profondeur incomplet.".into());
        }
        decode(&report, &self.ids).map(Some)
    }

    /// No pending I/O survives poll. OwnedHandle closes the collection and
    /// event both here and on an early drop. No device modes need restoring.
    pub fn finish(self) -> Result<(), String> {
        drop(self);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_to_distinct_explicit_analog_sensors() {
        assert!(channels(&[18, 31, 32, 33, 117, 118]).is_ok());
        for selection in [&[][..], &[0], &[117, 117], &[200], &[255]] {
            assert!(channels(selection).is_err());
        }
        let all: Vec<_> = keys().take(16).map(|p| p.0).collect();
        assert!(channels(&all[..15]).is_ok());
        assert!(channels(&all).is_err());
    }
    #[test]
    fn never_open_keyboard_gamepad_or_multiplexed_collections_for_depth() {
        let mut input = Input {
            usage_page: 1,
            usage: 0,
            length: 48,
            depth_fields: vec![(8, 47)],
            depth_buttons: 0,
            feature_length: 0,
            reports: vec![11],
        };
        assert!(input.depth());
        for usage in [5, 6, 0x80] {
            input.usage = usage;
            assert!(!input.depth());
        }
        input.usage = 0;
        input.reports.push(1);
        assert!(!input.depth());
        input.reports.pop();
        input.length = 47;
        assert!(!input.depth());
    }
    #[test]
    fn original_02a6_uses_no_count_byte_and_filters_unrequested_channels() {
        let mut data = [0u8; 48];
        data[..10].copy_from_slice(&[11, 118, 0x7f, 0xf8, 18, 0xff, 0xff, 117, 0x06, 0x66]);
        assert_eq!(decode(&data, &[117, 118, 31]).unwrap(), [1638, 32760, 0]);
        data[1..].fill(0);
        assert_eq!(decode(&data, &[117, 118]).unwrap(), [0, 0]);
        data[1..7].copy_from_slice(&[117, 1, 1, 117, 1, 1]);
        assert!(decode(&data, &[117]).is_err());
        assert!(decode(&data[..47], &[117]).is_err());
        data[0] = 7;
        assert!(decode(&data, &[117]).is_err());
    }
}
