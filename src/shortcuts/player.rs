//! Cancellable foreground-only playback. The hook never sleeps or injects.
use super::runtime::Job;
use super::*;
use std::hash::{BuildHasher, RandomState};
type Outcome = Result<(), &'static str>;

#[derive(Debug, PartialEq, Eq)]
enum Interrupt {
    Released,
    Abort(&'static str),
}
impl From<&'static str> for Interrupt {
    fn from(reason: &'static str) -> Self {
        Self::Abort(reason)
    }
}
impl Interrupt {
    fn message(self) -> &'static str {
        match self {
            Self::Released => "",
            Self::Abort(msg) => msg,
        }
    }
}
type Progress = Result<(), Interrupt>;

/// Prefix and suffix lengths count expanded steps, including delays. A quick
/// tap completes the prefix, skips the middle and runs the suffix once.
/// Only a physical release interrupts the middle into the suffix. Errors,
/// Escape, focus loss and stop requests skip the suffix. Synthetic releases
/// still run on every exit path through timed().
fn phases(
    steps: &[Step],
    start: u16,
    end: u16,
    interval: u16,
    mut execute: impl FnMut(bool, &Step) -> Progress,
) -> Progress {
    let (intro, rest) = steps.split_at(usize::from(start));
    let (middle, ending) = rest.split_at(rest.len() - usize::from(end));
    for step in intro {
        execute(false, step)?;
    }
    let pause = Step::Pause(u32::from(interval));
    'held: loop {
        for step in middle.iter().chain(std::iter::once(&pause)) {
            match execute(true, step) {
                Ok(()) => {}
                Err(Interrupt::Released) => break 'held,
                Err(abort) => return Err(abort),
            }
        }
    }
    for step in ending {
        execute(false, step)?;
    }
    Ok(())
}

// A cursor belongs to one binding. Changing window resets the sequence.
#[derive(Clone, Copy, Default)]
pub(super) struct Cursor {
    window: usize,
    index: usize,
}

impl Cursor {
    fn range(&self, window: usize, steps: &[Step]) -> std::ops::Range<usize> {
        let start = if self.window == window && self.index < steps.len() {
            self.index
        } else {
            0
        };
        let action = steps
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, s)| s.cost().0 != 0);
        let mut end = action.map_or(steps.len(), |(i, _)| i + 1);
        if steps[end..].iter().all(|s| s.cost().0 == 0) {
            end = steps.len();
        }
        start..end
    }
}

pub(super) fn held(key: u16) -> bool {
    unsafe { GetAsyncKeyState(key.into()) < 0 }
}

struct Player<'a> {
    job: &'a Job,
    binding: &'a Binding,
    stop: HANDLE,
    start: Instant,
    actions: usize,
    repeating: bool,
}

fn modifiers(allowed: u32) -> bool {
    [
        (MOD_CONTROL, VK_CONTROL),
        (MOD_ALT, VK_MENU),
        (MOD_SHIFT, VK_SHIFT),
        (MOD_WIN, VK_LWIN),
        (MOD_WIN, VK_RWIN),
    ]
    .into_iter()
    .any(|(flag, key)| allowed & flag == 0 && held(key))
}

impl Player<'_> {
    fn wait(&self, ms: u32, owned_mods: u32) -> Progress {
        let mut left = ms;
        loop {
            let slice = left.min(12);
            // SAFETY: listen keeps the stop handle alive until this reader exits.
            if unsafe { WaitForSingleObject(self.stop, slice) } != WAIT_TIMEOUT
                || self.job.cancelled()
            {
                return Err("".into());
            }
            if self.start.elapsed() >= Duration::from_millis(actions::MAX_MS) {
                return Err("Lecture interrompue après dix minutes.".into());
            }
            if self.job.window == 0 || unsafe { GetForegroundWindow() } as usize != self.job.window
            {
                return Err("Fenêtre modifiée, macro interrompue.".into());
            }
            if held(VK_ESCAPE) {
                return Err("Lecture interrompue.".into());
            }
            if modifiers(owned_mods) {
                return Err("Modificateur maintenu, macro interrompue.".into());
            }
            if matches!(self.binding.mode, Playback::Held(_))
                && !is_mouse(self.binding.trigger.key)
                && !held(self.binding.trigger.key)
            {
                return Err("".into());
            }
            if matches!(self.binding.mode, Playback::Phases { .. }) {
                if !is_mouse(self.binding.trigger.key) && !held(self.binding.trigger.key) {
                    self.job.mark_released();
                }
                if self.repeating && self.job.released() {
                    return Err(Interrupt::Released);
                }
            }
            left -= slice;
            if left == 0 {
                return Ok(());
            }
        }
    }

    fn execute(&mut self, step: &Step) -> Progress {
        self.wait(0, 0)?;
        self.actions += step.cost().0;
        if self.actions > actions::MAX_ACTIONS {
            return Err("Limite de 4 096 actions atteinte.".into());
        }
        match step {
            Step::Pause(ms) => self.wait(*ms, 0),
            Step::Random(lo, hi) => {
                let span = u64::from(hi - lo + 1);
                let random = RandomState::new().hash_one(Instant::now()) % span;
                self.wait(*lo + random as u32, 0)
            }
            Step::Press(key) => {
                if held(key.key) {
                    return Err("Touche déjà enfoncée.".into());
                }
                send_inputs(&inputs(*key)).map_err(Interrupt::from)
            }
            Step::Text(text) => {
                for ch in text.chars() {
                    self.wait(0, 0)?;
                    for unit in ch.encode_utf16(&mut [0; 2]) {
                        send_inputs(&unicode(*unit))?;
                    }
                }
                Ok(())
            }
            Step::Command(command) => {
                let _ = crate::commands::submit(command.as_ref().clone(), self.job.window);
                Ok(())
            }
            Step::Hold(ms, button) => {
                let (events, owned) = match button {
                    Button::Key(key) => {
                        if held(key.key) {
                            return Err("Touche déjà enfoncée.".into());
                        }
                        (inputs(*key), key.mods)
                    }
                    Button::Mouse(action) => {
                        mouse_target(self.job.window, (0, 0))?;
                        (mouse_inputs(*action), 0)
                    }
                };
                self.wait(0, 0)?;
                timed(&events, inject, || self.wait(*ms, owned))
            }
            Step::Mouse(button) => {
                let twice = *button == MouseAction::Double;
                let events = mouse_inputs(*button);
                for i in 0..if twice { 2 } else { 1 } {
                    if i == 1 {
                        self.wait(40, 0)?;
                    }
                    mouse_target(self.job.window, (0, 0))?;
                    self.wait(0, 0)?;
                    send_inputs(&events)?;
                }
                Ok(())
            }
            Step::Move(dx, dy) => {
                let pos = mouse_target(self.job.window, (*dx, *dy))?;
                self.wait(0, 0)?;
                // Use the verified relative pixel endpoint. Raw MOVE input can
                // accelerate beyond the target and cross the window boundary.
                if unsafe { SetCursorPos(pos.x, pos.y) } == 0 {
                    return Err("Déplacement du curseur refusé.".into());
                }
                Ok(())
            }
        }
    }
}

pub(super) fn play(stop: HANDLE, b: &Binding, job: &Job, cursor: &mut Cursor) -> Outcome {
    let mut player = Player {
        job,
        binding: b,
        stop,
        start: Instant::now(),
        actions: 0,
        repeating: false,
    };
    if let Playback::Phases {
        start,
        end,
        interval,
    } = b.mode
    {
        return phases(&b.steps, start, end, interval, |repeating, step| {
            player.repeating = repeating;
            player.execute(step)
        })
        .map_err(Interrupt::message);
    }
    let range = if b.mode == Playback::Sequence {
        cursor.range(job.window, &b.steps)
    } else {
        0..b.steps.len()
    };
    let selected = &b.steps[range.clone()];
    let held_mode = matches!(b.mode, Playback::Held(_));
    if !held_mode {
        // Release physical keyboard modifiers first. A side button is
        // consumed by the hook and is not a Windows keyboard modifier.
        while (!is_mouse(b.trigger.key) && held(b.trigger.key)) || modifiers(0) {
            if player.start.elapsed() >= Duration::from_secs(2) {
                return Err("Relâche le raccourci en moins de deux secondes.");
            }
            player
                .wait(12, MOD_CONTROL | MOD_SHIFT | MOD_ALT)
                .map_err(Interrupt::message)?;
        }
    }
    let mut remaining = if let Playback::Times(n) = b.mode {
        n
    } else {
        1
    };
    loop {
        for step in selected {
            player.execute(step).map_err(Interrupt::message)?;
        }
        match b.mode {
            Playback::Held(ms) | Playback::Toggle(ms) => {
                player.wait(u32::from(ms), 0).map_err(Interrupt::message)?
            }
            Playback::Queue if job.take_next() => {}
            Playback::Times(_) if remaining > 1 => remaining -= 1,
            Playback::Sequence => {
                *cursor = Cursor {
                    window: job.window,
                    index: range.end,
                };
                return Ok(());
            }
            _ => return Ok(()),
        }
    }
}

pub(super) fn unicode(unit: u16) -> [INPUT; 2] {
    [0, KEYEVENTF_KEYUP].map(|flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | flags,
                ..Default::default()
            },
        },
    })
}

pub(super) fn inputs(step: Chord) -> Vec<INPUT> {
    let keys = codes(step);
    keys.iter()
        .chain(keys.iter().rev())
        .enumerate()
        .map(|(i, &key)| {
            let mut flags = if i >= keys.len() { KEYEVENTF_KEYUP } else { 0 };
            if matches!(
                key,
                VK_UP
                    | VK_DOWN
                    | VK_RIGHT
                    | VK_LEFT
                    | VK_INSERT
                    | VK_DELETE
                    | VK_HOME
                    | VK_END
                    | VK_PRIOR
                    | VK_NEXT
                    | VK_DIVIDE
                    | VK_BROWSER_BACK..=VK_MEDIA_PLAY_PAUSE
            ) {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            }
        })
        .collect()
}

pub(super) fn check_target(
    expected: usize,
    foreground: usize,
    root: usize,
    busy: bool,
) -> Result<(), &'static str> {
    if busy {
        return Err("Bouton de souris déjà enfoncé.");
    }
    if expected == 0 || expected != foreground || expected != root {
        return Err("Le curseur doit rester sur la fenêtre active.");
    }
    Ok(())
}

pub(super) fn destination(point: POINT, (dx, dy): (i32, i32)) -> Option<POINT> {
    Some(POINT {
        x: point.x.checked_add(dx)?,
        y: point.y.checked_add(dy)?,
    })
}

fn mouse_target(window: usize, delta: (i32, i32)) -> Result<POINT, &'static str> {
    let mut origin = POINT::default();
    // SAFETY: valid local point and borrowed window handles for hit tests.
    if unsafe { GetCursorPos(&mut origin) } == 0 {
        return Err("Position du curseur indisponible.");
    }
    let end = destination(origin, delta).ok_or("Position de souris hors limites.")?;
    let busy = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2]
        .into_iter()
        .any(held);
    for position in [origin, end] {
        let target = unsafe { WindowFromPoint(position) };
        if target.is_null() {
            return Err("Aucune fenêtre sous le curseur.");
        }
        let root = unsafe { GetAncestor(target, GA_ROOT) };
        check_target(
            window,
            unsafe { GetForegroundWindow() } as usize,
            root as usize,
            busy,
        )?;
    }
    Ok(end)
}
pub(super) fn mouse_inputs(action: MouseAction) -> Vec<INPUT> {
    use MouseAction::*;
    const NOTCH: i32 = 120;
    let (press, release, data) = match action {
        Left | Double => (MOUSEEVENTF_LEFTDOWN, Some(MOUSEEVENTF_LEFTUP), 0),
        Right => (MOUSEEVENTF_RIGHTDOWN, Some(MOUSEEVENTF_RIGHTUP), 0),
        Middle => (MOUSEEVENTF_MIDDLEDOWN, Some(MOUSEEVENTF_MIDDLEUP), 0),
        Back => (
            MOUSEEVENTF_XDOWN,
            Some(MOUSEEVENTF_XUP),
            u32::from(XBUTTON1),
        ),
        Forward => (
            MOUSEEVENTF_XDOWN,
            Some(MOUSEEVENTF_XUP),
            u32::from(XBUTTON2),
        ),
        WheelRight => (MOUSEEVENTF_HWHEEL, None, NOTCH as u32),
        WheelLeft => (MOUSEEVENTF_HWHEEL, None, (-NOTCH) as u32),
        WheelUp => (MOUSEEVENTF_WHEEL, None, NOTCH as u32),
        WheelDown => (MOUSEEVENTF_WHEEL, None, (-NOTCH) as u32),
    };
    std::iter::once(press)
        .chain(release)
        .map(|flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    mouseData: data,
                    ..Default::default()
                },
            },
        })
        .collect()
}

fn inject(batch: &[INPUT]) -> usize {
    // Test binaries deny all playback by default. The opt-in desktop test
    // authorizes only its marked F23 pair while its own HWND has focus.
    #[cfg(test)]
    let Some(checked) = super::tests::native_test_output(batch) else {
        return 0;
    };
    #[cfg(test)]
    let batch = checked.as_slice();
    // SAFETY: at most eight initialized local keyboard or mouse events.
    unsafe {
        SendInput(
            batch.len() as u32,
            batch.as_ptr(),
            size_of::<INPUT>() as i32,
        ) as usize
    }
}

// Only used by user-armed game mappings. A release must survive focus loss.
pub(crate) fn game_key(window: usize, key: u16, down: bool) -> Result<(), String> {
    let events = inputs(Chord { mods: 0, key });
    if down && (window == 0 || unsafe { GetForegroundWindow() } as usize != window || held(key)) {
        return Err("Jeu inactif ou touche de sortie déjà enfoncée.".into());
    }
    let one = &events[usize::from(!down)];
    if inject(std::slice::from_ref(one)) != 1 {
        return Err("Windows a refusé la commande du jeu.".into());
    }
    Ok(())
}

fn send_inputs(events: &[INPUT]) -> Outcome {
    transmit(events, inject)
}

// Both normal and interrupted holds release precisely the accepted prefix.
// No wait, retry of a down event, or window check is allowed during cleanup.
pub(super) fn timed<E: From<&'static str>>(
    events: &[INPUT],
    mut send: impl FnMut(&[INPUT]) -> usize,
    wait: impl FnOnce() -> Result<(), E>,
) -> Result<(), E> {
    let half = events.len() / 2;
    let down = send(&events[..half]);
    if down == 0 {
        return Err("Appui refusé.".into());
    }
    let result = if down == half {
        wait()
    } else {
        Err("Appui incomplet.".into())
    };
    release(&events[events.len() - down..], &mut send)?;
    result
}

fn release(mut remaining: &[INPUT], send: &mut impl FnMut(&[INPUT]) -> usize) -> Outcome {
    for _ in 0..4 {
        remaining = &remaining[send(remaining)..];
        if remaining.is_empty() {
            return Ok(());
        }
    }
    Err("Échec du relâchement. Appuie puis relâche les touches ou le bouton concerné.")
}

pub(super) fn transmit(events: &[INPUT], mut send: impl FnMut(&[INPUT]) -> usize) -> Outcome {
    let len = events.len();
    let sent = send(events);
    if sent == len {
        return Ok(());
    }
    if sent == 0 {
        return Err("Envoi refusé. Vérifie les droits de la fenêtre cible.");
    }
    release(&events[sent.max(len - sent)..], &mut send)?;
    Err("Envoi incomplet. Touches ou boutons relâchés.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sequence_cursor_spans_each_action_with_its_delays() {
        let steps = sequence("50 ms, D, 20 ms, Texte Bonjour, 5 ms, Clic gauche, 12 ms").unwrap();
        let mut cursor = Cursor::default();
        for expected in [0..2, 2..4, 4..7, 0..2] {
            let range = cursor.range(2, &steps);
            assert_eq!(range, expected);
            cursor = Cursor {
                window: 2,
                index: range.end,
            };
        }
        assert_eq!(cursor.range(3, &steps), 0..2);
    }

    #[test]
    fn release_in_repeated_step_or_interval_plays_exactly_one_suffix() {
        let steps = sequence("A, B, C, D").unwrap();
        for release_at in 0..=4 {
            let mut visits = 0;
            let mut seen = Vec::new();
            let result = phases(&steps, 1, 1, 120, |middle, step| {
                if middle {
                    if visits == release_at {
                        return Err(Interrupt::Released);
                    }
                    visits += 1;
                }
                seen.push(step.clone());
                Ok(())
            });
            assert_eq!(result, Ok(()));
            let mut expected = vec![steps[0].clone()];
            expected.extend(
                [steps[1].clone(), steps[2].clone(), Step::Pause(120)]
                    .iter()
                    .cycle()
                    .take(release_at)
                    .cloned(),
            );
            expected.push(steps[3].clone());
            assert_eq!(seen, expected);
        }
    }

    #[test]
    fn forced_cancellation_does_not_run_the_release_phase() {
        let steps = sequence("A, B, C").unwrap();
        for reason in ["stop", "escape", "focus"] {
            let mut seen = Vec::new();
            let result = phases(&steps, 1, 1, 100, |middle, step| {
                if middle {
                    return Err(Interrupt::Abort(reason));
                }
                seen.push(step.clone());
                Ok(())
            });
            assert_eq!(result, Err(Interrupt::Abort(reason)));
            assert_eq!(seen, vec![steps[0].clone()]);
        }
        let mut flags = Vec::new();
        let result = timed(
            &mouse_inputs(MouseAction::Left),
            |batch| {
                flags.push(unsafe { batch[0].Anonymous.mi.dwFlags });
                1
            },
            || Err(Interrupt::Released),
        );
        assert_eq!(result, Err(Interrupt::Released));
        assert_eq!(flags, [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]);
    }
}
