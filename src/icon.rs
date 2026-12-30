//! Use the same PNG frames as the executable and the installer (tools/icons.cjs).
use egui::IconData;

pub fn data(size: u32) -> IconData {
    let ico = include_bytes!("../assets/RustSynapse.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    // The width and height bytes of a 256-pixel ICO frame are both zero.
    let (entries, _) = ico[6..6 + 16 * count].as_chunks::<16>();
    let entry = entries
        .iter()
        .find(|e| e[..2] == [size as u8; 2])
        .expect("missing RustSynapse icon size");
    let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
    let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
    let image = image::load_from_memory(&ico[offset..offset + len])
        .expect("invalid RustSynapse PNG")
        .into_rgba8();
    IconData {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    }
}

#[test]
fn shell_icon_includes_the_same_artwork_as_window_and_tray() {
    for size in [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256] {
        let icon = data(size);
        assert_eq!((icon.width, icon.height), (size, size));
        let pixel = |x, y| {
            let i = ((y * size + x) * 4) as usize;
            &icon.rgba[i..i + 4]
        };
        assert_eq!(pixel(0, 0)[3], 0);
        // All three terminals and the open centre must survive at tray sizes.
        assert_eq!(pixel(size / 2, size * 30 / 64)[3], 0);
        assert_eq!(pixel(size / 2, size / 6)[3], 0);
        for (x, y) in [(12, 15), (52, 15), (32, 52)] {
            let rgba = pixel(size * x / 64, size * y / 64);
            assert_eq!(rgba[3], 255);
            assert!(rgba[1] > 150 && rgba[0] < rgba[1] && rgba[2] < rgba[1]);
        }
    }
}
