use super::player::{check_target, destination, inputs, mouse_inputs, timed, transmit, unicode};
use super::*;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        CW_USEDEFAULT, CreateWindowExW, DestroyWindow, DispatchMessageW, GUITHREADINFO,
        GetGUIThreadInfo, GetMessageExtraInfo, IsIconic, IsWindowVisible, SW_SHOWNORMAL,
        SetForegroundWindow, ShowWindow, WM_CLOSE, WM_KEYDOWN, WM_KEYUP, WS_CAPTION,
        WS_EX_APPWINDOW, WS_SYSMENU,
    },
};

fn rule(trigger: &str, sequence: &str) -> Rule {
    Rule {
        name: "Essai".into(),
        trigger: trigger.into(),
        sequence: sequence.into(),
    }
}

#[test]
#[ignore = "Briefly reserves Ctrl+Alt+Shift+F24 on the interactive Windows desktop"]
fn windows_registration_is_exclusive_then_released() {
    // No playback, installed hook or injected input. The first worker
    // reserves an uncommon chord and releases it before the second retry.
    let make = || {
        vec![
            assignment(
                VK_F24,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT,
                "Test".into(),
                None,
            )
            .unwrap(),
        ]
    };
    let mut first = Shortcuts::default();
    let mut other = Shortcuts::default();
    first.install(make()).unwrap();
    assert!(first.active());
    assert!(other.install(make()).is_err());
    assert!(!other.active());
    drop(first);
    other.install(make()).unwrap();
    assert!(other.active());
    other.configure(&[]).unwrap();
    assert!(!other.active());
}

// A global hotkey can be dequeued after the user has switched applications.
// Pin the *last* SendInput boundary to the exact test HWND, independently of
// the normal player's foreground checks. No target is armed in ordinary tests.
static NATIVE_TARGET: AtomicUsize = AtomicUsize::new(0);
static F23_SENT: AtomicBool = AtomicBool::new(false);
const TEST_MARK: usize = 0x5253_4637;

fn test_foreground(window: HWND) -> bool {
    let mut pid = 0;
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: handles are borrowed, and both output buffers live through
    // these calls. Query the foreground input queue even on the player thread.
    unsafe {
        !window.is_null()
            && GetWindowThreadProcessId(window, &mut pid) != 0
            && pid == std::process::id()
            && IsWindowVisible(window) != 0
            && IsIconic(window) == 0
            && GetGUIThreadInfo(0, &mut info) != 0
            && info.hwndActive == window
            && info.hwndFocus == window
            && info.hwndMenuOwner.is_null()
            && GetForegroundWindow() == window
    }
}

pub(super) fn native_test_output(batch: &[INPUT]) -> Option<Vec<INPUT>> {
    let window = NATIVE_TARGET.load(Ordering::Acquire) as HWND;
    if window.is_null() || !matches!(batch.len(), 1 | 2) {
        return None;
    }
    let mut checked = batch.to_vec();
    for (i, event) in checked.iter_mut().enumerate() {
        if event.r#type != INPUT_KEYBOARD {
            return None;
        }
        // SAFETY: the tagged union is a keyboard record. Only the marker
        // changes, leaving the production key and down/up flags intact.
        let key = unsafe { &mut event.Anonymous.ki };
        let up = batch.len() == 1 || i == 1;
        if key.wVk != VK_F23 || key.dwFlags != if up { KEYEVENTF_KEYUP } else { 0 } {
            return None;
        }
        key.dwExtraInfo = TEST_MARK;
    }
    // One pair only. A single up is allowed solely for transmit's cleanup
    // of an incomplete pair, with the same foreground requirement.
    if (batch.len() == 2 && F23_SENT.swap(true, Ordering::AcqRel))
        || (batch.len() == 1 && !F23_SENT.load(Ordering::Acquire))
        || !test_foreground(window)
    {
        NATIVE_TARGET.store(0, Ordering::Release);
        return None;
    }
    Some(checked)
}

struct TestWindow(HWND);

impl Drop for TestWindow {
    fn drop(&mut self) {
        NATIVE_TARGET.store(0, Ordering::Release);
        // SAFETY: created and destroyed on this thread. The shortcut worker
        // has already joined before this guard is dropped, also on panic.
        unsafe { DestroyWindow(self.0) };
    }
}

impl TestWindow {
    fn open() -> Self {
        // SAFETY: use the built-in Win32 STATIC class as a top-level window.
        // All strings are static, with no class, callback or hook to retain.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                windows_sys::w!("STATIC"),
                windows_sys::w!("RustSynapse   /   Test F24 → F23"),
                WS_CAPTION | WS_SYSMENU,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                360,
                110,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(
            !hwnd.is_null(),
            "CreateWindowExW: {}",
            io::Error::last_os_error()
        );
        let window = Self(hwnd);
        // Ask once at startup. Never retake focus after it has moved away.
        unsafe {
            ShowWindow(hwnd, SW_SHOWNORMAL);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
        // The launcher may lack foreground permission. Let the tester
        // activate this visible window before reserving any global input.
        let mut msg = MSG::default();
        let until = Instant::now() + Duration::from_secs(30);
        while !test_foreground(hwnd) && Instant::now() < until {
            if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                assert!(!matches!(msg.message, WM_QUIT | WM_CLOSE));
                unsafe { DispatchMessageW(&msg) };
            } else {
                thread::sleep(Duration::from_millis(10));
            }
        }
        window.require_focus();
        window
    }

    fn require_focus(&self) {
        if !test_foreground(self.0) {
            NATIVE_TARGET.store(0, Ordering::Release);
            panic!("La fenêtre de test ne possède plus le premier plan.");
        }
    }

    fn check_free(&self, key: u16) {
        // SAFETY: use a local ID associated with this window, only for the
        // availability check. Refuse to fire another application's hotkey.
        unsafe {
            assert_ne!(
                RegisterHotKey(self.0, 7, MOD_NOREPEAT, key.into()),
                0,
                "Touche indisponible ({key})."
            );
            assert_ne!(UnregisterHotKey(self.0, 7), 0);
        }
    }
}

#[test]
#[ignore = "Interactive desktop only. Brief F24 registration and one F24 → F23 pair in the test window"]
fn windows_f24_hotkey_plays_f23_in_its_own_window() {
    let window = TestWindow::open();
    window.check_free(VK_F23);
    let mut shortcuts = Shortcuts::default();
    let mut profile = crate::assignments::Bindings::default();
    let rule = Rule {
        name: "Test F24".into(),
        trigger: String::new(),
        sequence: "35 ms, F23".into(),
    };
    profile.set(
        VK_F24,
        false,
        crate::assignments::Action::Macro(rule.name.clone()),
    );
    shortcuts
        .install(profile.compile(&[rule]).unwrap())
        .unwrap();
    assert!(shortcuts.active());
    let trigger = inputs(Chord {
        key: VK_F24,
        mods: 0,
    });
    assert_eq!(trigger.len(), 2);
    assert!(
        ![
            VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_ESCAPE, VK_F23, VK_F24
        ]
        .into_iter()
        .any(player::held)
    );
    F23_SENT.store(false, Ordering::Release);
    NATIVE_TARGET.store(window.0 as usize, Ordering::Release);
    transmit(&trigger, |batch| {
        window.require_focus();
        // SAFETY: the complete F24 pair (or its cleanup release) comes from
        // inputs(). WM_HOTKEY must be generated by Windows, never posted here.
        unsafe {
            SendInput(
                batch.len() as u32,
                batch.as_ptr(),
                size_of::<INPUT>() as i32,
            ) as usize
        }
    })
    .unwrap();

    let mut msg = MSG::default();
    let mut received = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(2);
    while received.len() < 2 && Instant::now() < deadline {
        window.require_focus();
        if let Some(error) = shortcuts.take_error() {
            panic!("{error}");
        }
        // SAFETY: read and dispatch only messages queued to our test thread.
        if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
            thread::sleep(Duration::from_millis(2));
            continue;
        }
        assert!(!matches!(msg.message, WM_QUIT | WM_CLOSE));
        if matches!(msg.message, WM_KEYDOWN | WM_KEYUP) && msg.wParam == usize::from(VK_F23) {
            assert_eq!(msg.hwnd, window.0);
            assert_eq!(unsafe { GetMessageExtraInfo() } as usize, TEST_MARK);
            received.push(msg.message);
        }
        unsafe { DispatchMessageW(&msg) };
    }
    NATIVE_TARGET.store(0, Ordering::Release);
    drop(shortcuts);
    window.check_free(VK_F24);
    assert_eq!(received, [WM_KEYDOWN, WM_KEYUP]);
}

#[test]
fn valid_macros_and_aliases() {
    assert_eq!(chord("Ctrl + MAJ + F8"), chord("shift+CTRL+f8"));
    assert!(validate(&[rule("Ctrl+Maj+F8", "Ctrl+C, Ctrl+V, Entrée")]).is_ok());
    assert!(validate(&[rule("Alt+F24", "Maj+Gauche, ESPACE, 0")]).is_ok());
    assert!(validate(&[rule("", "Ctrl+Début, Maj+Fin, Num0, Num9, NumPlus")]).is_ok());
}

#[test]
fn extended_keys_preserve_modifiers_and_reserved_keys() {
    assert_eq!(
        chord_codes("Ctrl+Virgule").unwrap(),
        [VK_CONTROL, VK_OEM_COMMA]
    );
    assert_eq!(chord_codes("Retour").unwrap(), [VK_BACK]);
    for (name, code) in [("Suppr", VK_DELETE), ("Actualiser", VK_BROWSER_REFRESH)] {
        let press = chord(name).unwrap();
        assert_eq!(press.key, code);
        let events = inputs(press);
        assert_eq!(
            unsafe { events[0].Anonymous.ki.dwFlags },
            KEYEVENTF_EXTENDEDKEY
        );
    }
    for key in ["Ctrl+Suppr", "Alt+Retour", "Ctrl+Alt+Del"] {
        assert!(validate(&[rule(key, "F8")]).is_err());
    }
    assert!(check_sequence("Ctrl+Alt+Delete").is_err());
    assert!(validate(&[rule("Ctrl+Virgule", "Ctrl+Virgule")]).is_err());
    for key in [WHEEL_LEFT, WHEEL_RIGHT] {
        assert!(is_mouse(key) && is_wheel(key));
        let mut b = assignment(key, 0, "Test".into(), Some("F8")).unwrap();
        b.set_playback(Playback::Held(100));
        assert!(RuleSet::new(&[]).compatible(&[b]).is_err());
    }
}

#[test]
fn optional_trigger_waits_and_bounded_repetition() {
    let text = "Ctrl+C, 150 ms, Ctrl+V ×2";
    assert!(validate(&[rule("", text)]).is_ok());
    let steps = sequence(text).unwrap();
    assert_eq!(steps.len(), 6);
    assert_eq!(&steps[..3], &steps[3..]);
    assert_eq!(steps[1], Step::Pause(150));
    for invalid in [
        "150 ms",
        "A, 0 ms",
        "A, 60001 ms",
        "A ×0",
        "A ×100",
        "A, 60000 ms ×11",
    ] {
        assert!(sequence(invalid).is_err(), "{invalid}");
    }
    for key in MEDIA {
        assert!(sequence(key).is_ok());
    }
}

#[test]
fn reject_invalid_reserved_and_unbounded_rules() {
    for trigger in [
        "Z",
        "SHIFT+A",
        "CTRL+",
        "CTRL+CTRL+A",
        "Alt+Tab",
        "ALT+F4",
        "CTRL+F12",
        "Ctrl+F25",
    ] {
        assert!(validate(&[rule(trigger, "A")]).is_err(), "{trigger}");
    }
    for sequence in [
        "",
        "A,,B",
        "CTRL+X,",
        "WIN+R",
        &["F2"; MAX_STEPS + 1].join(","),
    ] {
        assert!(validate(&[rule("Ctrl+F9", sequence)]).is_err());
    }
    assert!(validate(&vec![rule("", "A"); MAX_RULES + 1]).is_err());
}

#[test]
fn reject_duplicate_and_recursive_bindings() {
    let a = rule("Ctrl+Alt+K", "Ctrl+J");
    for b in [
        rule("Alt+Ctrl+K", "A"),
        rule("Ctrl+J", "B"),
        rule("Alt+X", "Alt+Ctrl+K"),
    ] {
        assert!(validate(&[a.clone(), b]).is_err());
    }
    assert!(validate(&[rule("Ctrl+K", "Ctrl+K")]).is_err());
}

#[test]
fn paired_key_releases_in_reverse_order() {
    let events = inputs(chord("CTRL+MAJ+LEFT").unwrap());
    let key_events: Vec<_> = events.iter().map(|e| unsafe { e.Anonymous.ki }).collect();
    assert_eq!(key_events.len(), 6);
    for i in 0..3 {
        let (down, up) = (key_events[i], key_events[5 - i]);
        assert_eq!(down.wVk, up.wVk);
        assert_eq!(down.dwFlags & KEYEVENTF_KEYUP, 0);
        assert_eq!(up.dwFlags, down.dwFlags | KEYEVENTF_KEYUP);
    }
    assert_eq!(key_events[2].dwFlags, KEYEVENTF_EXTENDEDKEY);
}

#[test]
fn partial_input_releases_exactly_the_unmatched_keys() {
    let events = inputs(chord("Ctrl+Alt+Maj+A").unwrap());
    for first in 0..=events.len() {
        let mut calls = 0;
        let mut released = Vec::new();
        let result = transmit(&events, |batch| {
            calls += 1;
            if calls == 1 {
                return first;
            }
            for event in batch {
                let ki = unsafe { event.Anonymous.ki };
                assert_ne!(ki.dwFlags & KEYEVENTF_KEYUP, 0);
            }
            released.push(unsafe { batch[0].Anonymous.ki.wVk });
            1
        });
        assert_eq!(result.is_ok(), first == events.len());
        let expected: Vec<_> = events[..first.min(events.len() - first)]
            .iter()
            .rev()
            .map(|e| unsafe { e.Anonymous.ki.wVk })
            .collect();
        assert_eq!(released, expected);
    }
    let mut calls = 0;
    let error = transmit(&events, |_| {
        calls += 1;
        usize::from(calls == 1)
    })
    .unwrap_err();
    assert_eq!(calls, 5);
    assert!(error.contains("Échec du relâchement"));
}

#[test]
fn click_and_wheel_are_outputs_only_and_never_move() {
    let expected = [
        (MOUSEEVENTF_LEFTDOWN, Some(MOUSEEVENTF_LEFTUP), 0),
        (MOUSEEVENTF_RIGHTDOWN, Some(MOUSEEVENTF_RIGHTUP), 0),
        (MOUSEEVENTF_MIDDLEDOWN, Some(MOUSEEVENTF_MIDDLEUP), 0),
        (MOUSEEVENTF_XDOWN, Some(MOUSEEVENTF_XUP), 1),
        (MOUSEEVENTF_XDOWN, Some(MOUSEEVENTF_XUP), 2),
        (MOUSEEVENTF_WHEEL, None, 120),
        (MOUSEEVENTF_WHEEL, None, -120),
        (MOUSEEVENTF_LEFTDOWN, Some(MOUSEEVENTF_LEFTUP), 0),
        (MOUSEEVENTF_HWHEEL, None, -120),
        (MOUSEEVENTF_HWHEEL, None, 120),
    ];
    for (text, (down, up, data)) in MOUSE_ACTIONS.into_iter().zip(expected) {
        assert!(check_shortcut(text).is_ok());
        assert!(validate(&[rule(text, "A")]).is_err());
        assert!(validate(&[rule(&format!("Ctrl+{text}"), "A")]).is_err());
        let steps = sequence(&format!("A, 100 ms, {text} ×2")).unwrap();
        assert_eq!(steps.len(), 6);
        assert_eq!(&steps[..3], &steps[3..]);
        let Step::Mouse(action) = &steps[2] else {
            panic!("mouse step missing")
        };
        let events = mouse_inputs(*action);
        let flags: Vec<_> = std::iter::once(down).chain(up).collect();
        assert_eq!(events.len(), flags.len());
        for (event, flag) in events.iter().zip(flags) {
            assert_eq!(event.r#type, INPUT_MOUSE);
            let mi = unsafe { event.Anonymous.mi };
            assert_eq!(mi.dwFlags, flag);
            assert_eq!((mi.dx, mi.dy, mi.mouseData as i32), (0, 0, data));
        }
    }
}

#[test]
fn mouse_needs_initial_foreground_root_and_free_buttons() {
    assert!(check_target(1, 1, 1, false).is_ok());
    assert!(check_target(1, 1, 1, true).is_err());
    assert!(check_target(0, 0, 0, false).is_err());
    assert!(check_target(1, 1, 2, false).is_err());
    assert!(check_target(1, 2, 2, false).is_err());
    assert!(check_target(1, 2, 1, false).is_err());
}

#[test]
fn click_cleanup_sends_only_release_and_wheel_is_never_retried() {
    let mut flags = Vec::new();
    assert!(
        transmit(&mouse_inputs(MouseAction::Left), |batch| {
            flags.push(unsafe { batch[0].Anonymous.mi.dwFlags });
            1
        })
        .is_err()
    );
    assert_eq!(flags, [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]);
    let mut calls = 0;
    assert!(
        transmit(&mouse_inputs(MouseAction::WheelUp), |_| {
            calls += 1;
            0
        })
        .is_err()
    );
    assert_eq!(calls, 1);
}

#[test]
fn extended_limits_keep_action_and_time_caps() {
    let rules: Vec<_> = (0..MAX_RULES)
        .map(|i| Rule {
            name: format!("Macro {i}"),
            ..rule("", "Clic droit")
        })
        .collect();
    assert!(validate(&rules).is_ok());
    let full = ["Clic gauche, 20 ms"; MAX_STEPS / 2].join(", ");
    assert!(sequence(&full).is_ok());
    assert!(sequence(&format!("{full}, 20 ms")).is_err());
    assert!(sequence(&format!("{full} ×2")).is_ok());
    assert!(sequence(&format!("{} ×9", ["A"; MAX_STEPS].join(","))).is_err());
    assert!(sequence("Molette haut ×99").is_ok());
    assert!(sequence("Clic droit, 60000 ms ×11").is_err());
    assert!(sequence("Clic gauche, 4294967295 ms").is_err());
}

#[test]
fn disabled_by_default() {
    let mut shortcuts = Shortcuts::default();
    assert!(shortcuts.0.is_none());
    shortcuts.configure(&[]).unwrap();
    assert!(shortcuts.configure(&[Rule::default()]).is_err());
    assert!(shortcuts.0.is_none());
    assert!(shortcuts.take_error().is_none());
}

#[test]
fn expanded_steps_accept_explicit_delays_and_reject_overflow() {
    assert!(
        check_sequence(
            "A, 1 ms, B, 60000 ms, Aléatoire 1 200, Maintien 1 Clic gauche, Déplacer -1000 1000"
        )
        .is_ok()
    );
    assert!(check_sequence("A, B, C ×99").is_ok());
    for bad in [
        "Déplacer 0 0",
        "Déplacer 1001 -5",
        "Déplacer 1 0 9",
        "Déplacer -2147483648 0",
        "Maintien 0 A",
        "Maintien 60001 B",
        "Maintien 1 Molette haut",
        "Maintien 3 Double clic",
        "Maintien 5 Échap",
        "Maintien 150 Alt+F4",
        "Aléatoire 2 1",
        "Aléatoire 0 1",
        "Aléatoire 1 60001",
        "Texte",
        "Texte A\nB",
        "A, 60000 ms ×99",
        "A ×256",
    ] {
        assert!(check_sequence(bad).is_err(), "{bad}");
    }
    assert!(validate(&[rule("Ctrl+F7", "Maintien 150 Ctrl+F7")]).is_err());
    let mut nested = rule("", "A");
    nested.name = "A".into();
    assert!(validate(&[nested, rule("", "Boucle 2, Macro A, Fin boucle")]).is_ok());
}

#[test]
fn modes_and_sources_are_checked_before_installation() {
    let valid = |key, mods, mode| {
        let mut b = assignment(key, mods, "Mouse".into(), Some("A")).unwrap();
        b.set_playback(mode);
        RuleSet::new(&[]).compatible(&[b]).is_ok()
    };
    assert!(valid(VK_F5, 0, Playback::Times(99)));
    assert!(!valid(VK_F5, 0, Playback::Times(0)));
    assert!(!valid(WHEEL_UP, 0, Playback::Held(100)));
    assert!(!valid(VK_F5, MOD_CONTROL, Playback::Held(100)));
    assert!(!valid(VK_F5, MOD_CONTROL, Playback::Toggle(100)));
    assert!(!valid(VK_F5, 0, Playback::Held(19)));
    assert!(valid(VK_F5, SIDE_5, Playback::Held(20)));
    assert!(valid(VK_XBUTTON2, SIDE, Playback::Toggle(2000)));
    assert!(!valid(VK_F5, 0, Playback::Toggle(2001)));
    assert!(valid(WHEEL_DOWN, 0, Playback::Sequence));
}

#[test]
fn unicode_has_paired_utf16_units_and_no_virtual_key() {
    let raw = " café, × 🎨 %20 ms";
    let steps = sequence(&format!("Texte {}", crate::program::encode(raw))).unwrap();
    assert_eq!(steps[0], Step::Text(raw.into()));
    for unit in raw.encode_utf16() {
        let pair = unicode(unit);
        for (i, event) in pair.iter().enumerate() {
            let k = unsafe { event.Anonymous.ki };
            assert_eq!(k.wVk, 0);
            assert_eq!(k.wScan, unit);
            assert_eq!(
                k.dwFlags,
                KEYEVENTF_UNICODE | if i == 0 { 0 } else { KEYEVENTF_KEYUP }
            );
        }
    }
    assert_eq!(
        chord_codes("Ctrl+Maj+F5").unwrap(),
        vec![VK_CONTROL, VK_SHIFT, VK_F5]
    );
    assert_eq!(chord_codes("Muet").unwrap(), vec![VK_VOLUME_MUTE]);
    assert!(chord_codes("Clic gauche").is_err());
    let p = destination(POINT { x: 8, y: 4 }, (-10, 1)).unwrap();
    assert_eq!((p.x, p.y), (-2, 5));
    assert!(destination(POINT { x: i32::MAX, y: 4 }, (1, 1)).is_none());
}

#[test]
fn cancelled_and_partial_holds_release_only_the_accepted_prefix() {
    let events = inputs(chord("Ctrl+Maj+A").unwrap());
    for count in 0..=3 {
        let mut calls = 0;
        let mut released = Vec::new();
        let mut waited = false;
        let result = timed(
            &events,
            |batch| {
                calls += 1;
                if calls == 1 {
                    return count;
                }
                let key = unsafe { batch[0].Anonymous.ki };
                assert_ne!(key.dwFlags & KEYEVENTF_KEYUP, 0);
                released.push(key.wVk);
                1
            },
            || {
                waited = true;
                Err("stop")
            },
        );
        assert!(result.is_err());
        assert_eq!(waited, count == 3);
        assert_eq!(
            released,
            [VK_CONTROL, VK_SHIFT, VK_A][..count]
                .iter()
                .copied()
                .rev()
                .collect::<Vec<_>>()
        );
    }
    let mut sent = Vec::new();
    let result = timed(
        &mouse_inputs(MouseAction::Right),
        |batch| {
            sent.push(unsafe { batch[0].Anonymous.mi.dwFlags });
            1
        },
        || Err("focus lost"),
    );
    assert_eq!(result, Err("focus lost"));
    assert_eq!(sent, [MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP]);
}

#[test]
fn application_and_site_are_terminal_even_in_nested_macros() {
    let mut launch = rule("", r"Lancer C:\Apps\Example.exe");
    launch.name = "Dossier".into();
    assert!(validate(&[launch.clone(), rule("Ctrl+F7", "A, Macro Dossier")]).is_ok());
    for seq in [
        "Macro Dossier ×2",
        "Boucle 2, Macro Dossier, Fin boucle",
        "Macro Dossier, 1 ms",
        "Site https://example.org, Macro Dossier",
        "Site https://example.org ×2",
    ] {
        assert!(
            validate(&[launch.clone(), rule("Ctrl+F7", seq)]).is_err(),
            "{seq}"
        );
    }
    let mut bound = assignment(VK_F5, 0, "Lien".into(), Some("Site https://example.org")).unwrap();
    bound.set_playback(Playback::Toggle(50));
    assert!(RuleSet::new(&[]).compatible(&[bound]).is_err());
    let mut clutch = assignment(VK_XBUTTON2, SIDE, "DPI".into(), None).unwrap();
    clutch.set_command(Command::Clutch(400));
    assert!(RuleSet::new(&[]).compatible(&[clutch]).is_ok());
}

#[test]
fn phase_boundaries_use_expanded_steps_and_wide_counts() {
    let valid = |key, mods, start, end, interval, text: &str| {
        let mut b = assignment(key, mods, "Découpage".into(), Some(text)).unwrap();
        b.set_playback(Playback::Phases {
            start,
            end,
            interval,
        });
        RuleSet::new(&[]).compatible(&[b]).is_ok()
    };
    assert!(valid(VK_F5, 0, 1, 1, 20, "A, B, C"));
    assert!(valid(VK_MBUTTON, SIDE_5, 2, 2, 2000, "A, 10 ms, C ×2"));
    for (start, end, interval) in [
        (0, 1, 50),
        (1, 0, 50),
        (1, 2, 50),
        (u16::MAX, 2, 50),
        (1, 1, 19),
        (1, 1, 2001),
    ] {
        assert!(!valid(VK_F5, 0, start, end, interval, "A, B, C"));
    }
    assert!(!valid(VK_F5, MOD_CONTROL, 1, 1, 80, "A, B, C"));
    assert!(!valid(WHEEL_DOWN, 0, 1, 1, 80, "A, B, C"));
    assert!(!valid(VK_F5, 0, 1, 1, 80, "A, B, Site https://example.org"));
}
