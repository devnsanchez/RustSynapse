//! The installing thread owns the Win32 registrations and mouse hook.
//! Only a binding ID, destination and cancellation state cross to the reader.
use super::player::held;
use super::*;
use std::{cell::Cell, rc::Rc};

static PLAYING: AtomicBool = AtomicBool::new(false);

// Each binding can have one current activation. An explicit Queue permits
// four extra requests for that same binding, in the same foreground window.
#[derive(Default)]
struct Signal {
    pending: AtomicUsize,
    released: AtomicBool,
    generation: AtomicUsize,
    window: AtomicUsize,
}

pub(super) struct Job {
    pub(super) id: usize,
    pub(super) window: usize,
    created: Instant,
    signal: Arc<Signal>,
    generation: usize,
    gate: &'static AtomicBool,
}

impl Job {
    pub(super) fn cancelled(&self) -> bool {
        self.signal.generation.load(Ordering::Acquire) != self.generation
    }
    pub(super) fn released(&self) -> bool {
        self.signal.released.load(Ordering::Acquire)
    }
    pub(super) fn mark_released(&self) {
        self.signal.released.store(true, Ordering::Release);
    }
    pub(super) fn take_next(&self) -> bool {
        self.signal.pending.fetch_sub(1, Ordering::AcqRel) > 1
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.signal.pending.store(0, Ordering::Release);
        self.gate.store(false, Ordering::Release);
    }
}

struct Route {
    trigger: Chord,
    disabled: bool,
    mode: Playback,
    command: Option<Command>,
    clutch: Cell<Option<(usize, Instant, u64)>>,
    signal: Arc<Signal>,
}

impl Route {
    fn immediate(&self) -> bool {
        matches!(self.mode, Playback::Held(_) | Playback::Phases { .. }) || self.command.is_some()
    }

    fn release(&self) {
        if let (Some((window, _, ticket)), Some(cmd)) = (self.clutch.take(), &self.command) {
            crate::commands::release(cmd.clone(), window, ticket);
        }
        if matches!(self.mode, Playback::Phases { .. }) {
            self.signal.released.store(true, Ordering::Release);
        }
        if matches!(self.mode, Playback::Held(_)) {
            self.signal.generation.fetch_add(1, Ordering::Release);
        }
    }

    fn cancel(&self) {
        // Publish cancellation before the up edge. A phased macro must
        // never mistake a forced shutdown for a request to play its ending.
        self.signal.generation.fetch_add(1, Ordering::Release);
        self.release();
    }
}

// Rc never crosses threads. The callback and message pump share the same
// command state, including the release owed for each active DPI clutch.
#[derive(Clone)]
struct Trigger {
    sender: mpsc::SyncSender<Job>,
    gate: &'static AtomicBool,
    routes: Rc<Vec<Route>>,
    errors: mpsc::SyncSender<String>,
}

impl Trigger {
    fn channel(
        bindings: &[Binding],
        errors: mpsc::SyncSender<String>,
        gate: &'static AtomicBool,
    ) -> (Self, mpsc::Receiver<Job>) {
        let routes = bindings
            .iter()
            .map(|b| Route {
                trigger: b.trigger,
                disabled: b.steps.is_empty() && b.command.is_none(),
                mode: b.mode,
                command: b.command.clone(),
                clutch: Cell::new(None),
                signal: Arc::default(),
            })
            .collect();
        let (sender, rx) = mpsc::sync_channel(1);
        (
            Self {
                sender,
                gate,
                routes: Rc::new(routes),
                errors,
            },
            rx,
        )
    }

    fn warn(&self, text: &str) {
        let _ = self.errors.try_send(text.into());
    }

    fn submit(&self, id: usize, window: usize) {
        let route = &self.routes[id];
        if route.disabled || window == 0 {
            return;
        }
        if let Some(cmd) = &route.command {
            if route.clutch.get().is_none() && !held(VK_ESCAPE) {
                let ticket = crate::commands::submit(cmd.clone(), window);
                if cmd.is_hold()
                    && let Some(ticket) = ticket
                {
                    route.clutch.set(Some((window, Instant::now(), ticket)));
                }
            }
            return;
        }
        let signal = &route.signal;
        if signal.pending.load(Ordering::Acquire) > 0 {
            if matches!(route.mode, Playback::Toggle(_)) {
                route.cancel();
                return;
            }
            if matches!(route.mode, Playback::Queue)
                && signal.window.load(Ordering::Acquire) == window
            {
                if signal
                    .pending
                    .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                        (1..=4).contains(&n).then_some(n + 1)
                    })
                    .is_ok()
                {
                    return;
                }
                self.warn("File pleine ou terminée. Action ignorée.");
                return;
            }
        }
        if self
            .gate
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            self.warn("Action ignorée. Une autre action est déjà en cours.");
            return;
        }
        signal.released.store(false, Ordering::Release);
        signal.window.store(window, Ordering::Release);
        signal.pending.store(1, Ordering::Release);
        let job = Job {
            id,
            window,
            created: Instant::now(),
            signal: signal.clone(),
            generation: signal.generation.load(Ordering::Acquire),
            gate: self.gate,
        };
        if self.sender.try_send(job).is_err() {
            self.warn("Action ignorée. Lecteur indisponible.");
        }
    }

    fn release_layer(&self, layer: u32) {
        for route in self.routes.iter().filter(|r| r.trigger.mods == layer) {
            route.release();
        }
    }

    fn poll_clutches(&self) -> bool {
        let mut active = false;
        for r in self.routes.iter() {
            if let Some((window, since, _)) = r.clutch.get() {
                if held(VK_ESCAPE)
                    || unsafe { GetForegroundWindow() } as usize != window
                    || (!is_mouse(r.trigger.key) && !held(r.trigger.key))
                    || since.elapsed() >= Duration::from_secs(10)
                {
                    r.release();
                } else {
                    active = true;
                }
            }
        }
        active
    }
}

#[derive(Clone, Copy)]
struct Click {
    // None marks a press swallowed after a side reservation failed.
    id: Option<usize>,
    window: usize,
}

struct Mouse {
    layer: u32,
    clicks: [Option<Click>; 3],
    side: Option<(Instant, usize)>,
    side_down: bool,
    stop: HANDLE,
    temporary: Vec<i32>,
    play: Trigger,
}
thread_local! { static MOUSE: RefCell<Option<Mouse>>=const{RefCell::new(None)}; }

impl Mouse {
    fn abort_side(&mut self) {
        for route in
            self.play.routes.iter().filter(|r| {
                r.trigger.mods == self.layer && matches!(r.mode, Playback::Phases { .. })
            })
        {
            route.cancel();
        }
        self.release();
    }

    fn release(&mut self) {
        self.side = None;
        self.play.release_layer(self.layer);
        for id in self.temporary.drain(..) {
            if unsafe { UnregisterHotKey(null_mut(), id) } == 0 {
                // Thread exit releases all registrations if Windows lost an ID.
                unsafe { SetEvent(self.stop) };
                self.play
                    .warn("Affectations arrêtées. Échec de libération d’une touche.");
            }
        }
    }

    fn press_side(&mut self, window: usize, mut register: impl FnMut(i32, u16) -> bool) {
        if self.side_down {
            self.abort_side();
        } else {
            self.release();
        }
        // Keep ownership of the physical down AND up even when reservation
        // fails. Otherwise button 4/5 unexpectedly navigates Back/Forward.
        self.side_down = true;
        if window == 0 {
            return;
        }
        for (i, r) in self.play.routes.iter().enumerate() {
            let key = r.trigger.key;
            if r.trigger.mods != self.layer
                || is_mouse(key)
                || self
                    .play
                    .routes
                    .iter()
                    .any(|other| other.trigger == Chord { key, mods: 0 })
            {
                continue;
            }
            let id = i as i32 + 1;
            if !register(id, key) {
                self.release();
                self.play
                    .warn("Couche latérale indisponible. Une touche est déjà réservée.");
                return;
            }
            self.temporary.push(id);
        }
        self.side = Some((Instant::now(), window));
    }

    fn keyboard(&self, index: usize) -> Option<usize> {
        let trigger = self.play.routes.get(index)?.trigger;
        if self.side_down
            && trigger.mods == 0
            && let Some(i) = self
                .play
                .routes
                .iter()
                .position(|k| k.trigger.mods == self.layer && k.trigger.key == trigger.key)
        {
            return self.side.is_some().then_some(i);
        }
        (trigger.mods != self.layer || self.side.is_some()).then_some(index)
    }

    fn finish_click(&mut self, index: usize) -> bool {
        let Some(click) = self.clicks[index].take() else {
            return false;
        };
        if let Some(id) = click.id {
            let route = &self.play.routes[id];
            if route.immediate() {
                route.release();
            } else {
                self.play.submit(id, click.window);
            }
        }
        true
    }

    fn event(&mut self, key: u16, down: bool) -> bool {
        if side_button(self.layer) == Some(key) {
            if down {
                let window = unsafe { GetForegroundWindow() } as usize;
                self.press_side(window, |id, k| unsafe {
                    RegisterHotKey(null_mut(), id, MOD_NOREPEAT, k.into()) != 0
                });
                return true;
            }
            self.release();
            return std::mem::take(&mut self.side_down);
        }
        if let Some(index) = mouse_index(key) {
            if !down {
                return self.finish_click(index);
            }
            // Never play a stale down after a missing up.
            if let Some(Click { id: Some(i), .. }) = self.clicks[index].take() {
                self.play.routes[i].cancel();
            }
        } else if !is_wheel(key) {
            return false;
        }
        if held(VK_LWIN) || held(VK_RWIN) {
            return false;
        }
        let mut mods = 0;
        for (modifier, flag) in [
            (VK_SHIFT, MOD_SHIFT),
            (VK_CONTROL, MOD_CONTROL),
            (VK_MENU, MOD_ALT),
        ] {
            if held(modifier) {
                mods |= flag;
            }
        }
        let find = |m| {
            self.play
                .routes
                .iter()
                .position(|r| r.trigger == Chord { key, mods: m })
        };
        let shifted = if self.side_down && mods == 0 {
            find(self.layer)
        } else {
            None
        };
        let Some(id) = shifted.or_else(|| find(mods)) else {
            return false;
        };
        let window = unsafe { GetForegroundWindow() } as usize;
        let blocked = shifted.is_some() && self.side.is_none();
        if let Some(index) = mouse_index(key) {
            self.clicks[index] = Some(Click {
                id: (!blocked).then_some(id),
                window,
            });
        }
        if !blocked && (is_wheel(key) || self.play.routes[id].immediate()) {
            self.play.submit(id, window);
        }
        true
    }
}

fn event_key(msg: u32, data: u32) -> u16 {
    let high = (data >> 16) as u16;
    match msg {
        WM_MBUTTONDOWN | WM_MBUTTONUP => VK_MBUTTON,
        WM_MOUSEWHEEL if high as i16 > 0 => WHEEL_UP,
        WM_MOUSEWHEEL if (high as i16) < 0 => WHEEL_DOWN,
        WM_MOUSEHWHEEL if high as i16 > 0 => WHEEL_RIGHT,
        WM_MOUSEHWHEEL if (high as i16) < 0 => WHEEL_LEFT,
        WM_XBUTTONDOWN | WM_XBUTTONUP => match high {
            XBUTTON1 => VK_XBUTTON1,
            XBUTTON2 => VK_XBUTTON2,
            _ => 0,
        },
        _ => 0,
    }
}

unsafe extern "system" fn mouse_callback(code: i32, msg: usize, data: isize) -> isize {
    let msg32 = msg as u32;
    if code == HC_ACTION as i32
        && data != 0
        && matches!(
            msg32,
            WM_XBUTTONDOWN
                | WM_XBUTTONUP
                | WM_MBUTTONDOWN
                | WM_MBUTTONUP
                | WM_MOUSEWHEEL
                | WM_MOUSEHWHEEL
        )
    {
        // SAFETY: for HC_ACTION Windows supplies MSLLHOOKSTRUCT for this callback.
        let event = unsafe { &*(data as *const MSLLHOOKSTRUCT) };
        if event.flags & LLMHF_INJECTED == 0 {
            let key = event_key(msg32, event.mouseData);
            let down = matches!(
                msg32,
                WM_XBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL
            );
            let consume = MOUSE
                .try_with(|cell| {
                    cell.try_borrow_mut()
                        .is_ok_and(|mut m| m.as_mut().is_some_and(|mouse| mouse.event(key, down)))
                })
                .unwrap_or(false);
            if consume {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(null_mut(), code, msg, data) }
}

pub(super) fn listen(
    stop: &OwnedHandle,
    bindings: &[Binding],
    errors: mpsc::SyncSender<String>,
    ready: mpsc::SyncSender<Result<(), String>>,
) {
    let (play_tx, play_rx) = Trigger::channel(bindings, errors.clone(), &PLAYING);
    let layer = bindings
        .iter()
        .map(|b| b.trigger.mods)
        .find(|m| side_button(*m).is_some())
        .unwrap_or(SIDE);
    let needs_mouse = bindings
        .iter()
        .any(|b| is_mouse(b.trigger.key) || b.trigger.mods == layer);
    let hook = if needs_mouse {
        // SAFETY: this callback runs on the installing thread; the module
        // stays loaded until the hook is removed before thread shutdown.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_callback),
                GetModuleHandleW(null()),
                0,
            )
        };
        if hook.is_null() {
            let _ = ready.send(Err(format!(
                "Affectations souris indisponibles ({})",
                io::Error::last_os_error()
            )));
            return;
        }
        MOUSE.set(Some(Mouse {
            // A plain mapping on button 4 remains usable without a layer.
            layer: if bindings.iter().any(|b| b.trigger.mods == layer) {
                layer
            } else {
                u32::MAX
            },
            clicks: [None; 3],
            side: None,
            side_down: false,
            stop: stop.as_raw_handle(),
            temporary: Vec::new(),
            play: play_tx.clone(),
        }));
        Some(hook)
    } else {
        None
    };
    thread::scope(|scope| {
        let report = errors.clone();
        let (started, reader) = mpsc::sync_channel(0);
        scope.spawn(move || {
            let mut cursors = vec![player::Cursor::default(); bindings.len()];
            if started.send(()).is_err() {
                return;
            }
            while let Ok(job) = play_rx.recv() {
                let b = &bindings[job.id];
                let result = if job.created.elapsed() > Duration::from_millis(100) {
                    Err("Déclenchement tardif ignoré.")
                } else {
                    player::play(stop.as_raw_handle(), b, &job, &mut cursors[job.id])
                };
                if let Err(why) = result
                    && !why.is_empty()
                {
                    let _ = report.try_send(format!("{} · {why}", b.name));
                }
            }
        });
        if reader.recv().is_ok() && ready.send(Ok(())).is_ok() {
            pump(stop.as_raw_handle(), bindings, &play_tx, errors);
        }
        // SAFETY: stop is owned until this scope has joined the reader.
        unsafe { SetEvent(stop.as_raw_handle()) };
        if let Some(hook) = hook {
            unsafe { UnhookWindowsHookEx(hook) };
            if let Some(mut mouse) = MOUSE.take() {
                mouse.abort_side();
            }
        }
        for r in play_tx.routes.iter() {
            r.cancel();
        }
        drop(play_tx);
    });
}

fn pump(stop: HANDLE, bindings: &[Binding], play_tx: &Trigger, errors: mpsc::SyncSender<String>) {
    let mut msg = MSG::default();
    loop {
        let timeout = MOUSE.with_borrow_mut(|state| {
            if let Some(m) = state
                && let Some((since, window)) = m.side
            {
                if since.elapsed() >= Duration::from_secs(8)
                    || held(VK_ESCAPE)
                    || unsafe { GetForegroundWindow() } as usize != window
                {
                    m.abort_side();
                    m.play
                        .warn("Couche suspendue. Relâche le bouton latéral pour la réarmer.");
                } else {
                    return 50;
                }
            }
            INFINITE
        });
        let timeout = if play_tx.poll_clutches() { 12 } else { timeout };
        // SAFETY: the owner holds the event. PeekMessage also dispatches hook callbacks.
        let result = unsafe {
            MsgWaitForMultipleObjectsEx(1, &stop, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if result == WAIT_TIMEOUT {
            continue;
        }
        if result == WAIT_OBJECT_0 {
            return;
        }
        if result != WAIT_OBJECT_0 + 1 {
            let _ = errors.try_send("Écoute des raccourcis interrompue.".into());
            return;
        }
        if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
            continue;
        }
        if msg.message == WM_QUIT {
            return;
        }
        if msg.message != WM_HOTKEY {
            continue;
        }
        let index = msg.wParam.wrapping_sub(1);
        let Some(b) = bindings.get(index) else {
            continue;
        };
        if (msg.lParam as u32 >> 16) != u32::from(b.trigger.key)
            || (msg.lParam as u32 & 0xf) != (b.trigger.mods & 0xf)
        {
            continue;
        }
        let action = MOUSE.with_borrow(|m| {
            m.as_ref()
                .map_or(Some(index), |mouse| mouse.keyboard(index))
        });
        if let Some(id) = action {
            play_tx.submit(id, unsafe { GetForegroundWindow() } as usize);
        }
    }
}

/// Local loopback for the test page. This route never installs hooks or hotkeys.
/// The user library cannot supply actions. Only these fixed text markers can run.
pub(crate) struct Loopback {
    stop: Arc<OwnedHandle>,
    worker: Option<JoinHandle<()>>,
    result: mpsc::Receiver<Result<(), String>>,
}

impl Drop for Loopback {
    fn drop(&mut self) {
        unsafe { SetEvent(self.stop.as_raw_handle()) };
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl Loopback {
    pub(crate) fn result(&self) -> Option<Result<(), String>> {
        match self.result.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("Lecteur arrêté.".into())),
            _ => None,
        }
    }

    pub(crate) fn start(index: usize) -> Result<Self, String> {
        let bindings = crate::lab::samples()?;
        let expected = bindings.get(index).ok_or("Test introuvable.")?.trigger;
        let mut pid = 0;
        // SAFETY: this foreground window must belong to this UI thread.
        let hwnd = unsafe { GetForegroundWindow() };
        let thread_id = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if hwnd.is_null()
            || pid != std::process::id()
            || thread_id != unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
        {
            return Err("Garde RustSynapse au premier plan.".into());
        }
        let window = hwnd as usize;
        let handle = unsafe { CreateEventW(null(), 1, 0, null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error().to_string());
        }
        let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(handle) });
        let (errors, err) = mpsc::sync_channel(2);
        let (tx, rx) = Trigger::channel(&bindings, errors, &PLAYING);
        if is_mouse(expected.key) {
            let mut mouse = Mouse {
                layer: u32::MAX,
                clicks: [None; 3],
                side: None,
                side_down: false,
                stop: handle,
                temporary: vec![],
                play: tx,
            };
            // Exercise the same Win32 button-data decoder as the live hook.
            // No mouse input is emitted and the cursor is never moved.
            let (down, up, data) = match expected.key {
                VK_XBUTTON1 => (WM_XBUTTONDOWN, WM_XBUTTONUP, u32::from(XBUTTON1) << 16),
                VK_XBUTTON2 => (WM_XBUTTONDOWN, WM_XBUTTONUP, u32::from(XBUTTON2) << 16),
                VK_MBUTTON => (WM_MBUTTONDOWN, WM_MBUTTONUP, 0),
                _ => return Err("Commande de test inconnue.".into()),
            };
            if !mouse.event(event_key(down, data), true) || !mouse.event(event_key(up, data), false)
            {
                return Err("Relâche les modificateurs et le bouton, puis réessaie.".into());
            }
        } else {
            tx.submit(index, window);
        }
        let job = rx.try_recv().map_err(|_| {
            err.try_recv()
                .unwrap_or_else(|_| "Déclenchement non reçu.".into())
        })?;
        if job.window != window || job.id != index {
            return Err("Fenêtre ou commande modifiée.".into());
        }
        let signal = stop.clone();
        let (done, result) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("RustSynapse test".into())
            .spawn(move || {
                let result = player::play(
                    signal.as_raw_handle(),
                    &bindings[job.id],
                    &job,
                    &mut player::Cursor::default(),
                )
                .map_err(|e| {
                    if e.is_empty() {
                        "Test annulé.".to_string()
                    } else {
                        e.to_owned()
                    }
                });
                let _ = done.send(result);
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            worker: Some(worker),
            result,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bind(key: u16, mods: u32, mode: Playback) -> Binding {
        let mut b = assignment(key, mods, "Essai".into(), Some("F7")).unwrap();
        b.set_playback(mode);
        b
    }
    #[test]
    fn exclusive_playback_queues_only_same_source_and_window() {
        static GATE: AtomicBool = AtomicBool::new(false);
        let bindings = [
            bind(VK_F5, 0, Playback::Queue),
            bind(VK_F6, 0, Playback::Once),
        ];
        let (tx, errors) = mpsc::sync_channel(10);
        let (player, rx) = Trigger::channel(&bindings, tx.clone(), &GATE);
        let (other, other_rx) = Trigger::channel(&bindings, tx, &GATE);
        player.submit(0, 42);
        let job = rx.try_recv().unwrap();
        for _ in 0..5 {
            player.submit(0, 42);
        }
        player.submit(0, 33);
        player.submit(1, 42);
        other.submit(0, 42);
        assert_eq!(errors.try_iter().count(), 4);
        for _ in 0..4 {
            assert!(job.take_next());
        }
        assert!(!job.take_next());
        drop(job);
        assert!(rx.try_recv().is_err() && other_rx.try_recv().is_err());
        drop(rx);
        player.submit(1, 42);
        assert!(errors.try_recv().is_ok());
        other.submit(1, 99);
        assert_eq!(other_rx.try_recv().unwrap().window, 99);
    }

    #[test]
    fn second_activation_stops_toggle_and_up_stops_held() {
        static GATE: AtomicBool = AtomicBool::new(false);
        let bindings = [
            bind(VK_F5, 0, Playback::Toggle(50)),
            bind(VK_MBUTTON, SIDE, Playback::Held(80)),
        ];
        let (player, rx) = Trigger::channel(&bindings, mpsc::sync_channel(1).0, &GATE);
        player.submit(0, 42);
        let job = rx.try_recv().unwrap();
        assert!(!job.cancelled());
        player.submit(0, 42);
        assert!(job.cancelled());
        drop(job);
        player.submit(1, 42);
        let job = rx.try_recv().unwrap();
        player.release_layer(SIDE);
        assert!(job.cancelled());
    }

    #[test]
    fn failed_side_reservation_consumes_both_edges_without_falling_back() {
        static GATE: AtomicBool = AtomicBool::new(false);
        for layer in [SIDE, SIDE_5] {
            let bindings = [
                bind(VK_F5, 0, Playback::Once),
                bind(VK_F5, layer, Playback::Once),
                bind(VK_A, layer, Playback::Once),
            ];
            let (tx, errors) = mpsc::sync_channel(4);
            let (play, rx) = Trigger::channel(&bindings, tx, &GATE);
            let mut mouse = Mouse {
                layer,
                clicks: [None; 3],
                side: None,
                side_down: false,
                stop: null_mut(),
                temporary: Vec::new(),
                play,
            };
            let button = side_button(layer).unwrap();
            assert!(!mouse.event(button, false));
            mouse.press_side(42, |_, _| false);
            assert!(errors.try_recv().is_ok());
            assert!(mouse.side_down && mouse.side.is_none());
            assert_eq!(mouse.keyboard(0), None);
            assert!(mouse.event(button, false));
            assert!(!mouse.event(button, false));
            assert_eq!(mouse.keyboard(0), Some(0));
            assert_eq!(mouse.keyboard(2), None);
            mouse.side_down = true;
            mouse.side = Some((Instant::now(), 42));
            assert_eq!(mouse.keyboard(0), Some(1));
            assert_eq!(mouse.keyboard(2), Some(2));
            assert!(mouse.event(button, false));
            mouse.clicks[2] = Some(Click {
                id: Some(0),
                window: 123,
            });
            assert!(mouse.event(VK_MBUTTON, false));
            assert!(!mouse.event(VK_MBUTTON, false));
            assert_eq!(rx.try_recv().unwrap().window, 123);
        }
        assert_eq!(event_key(WM_MOUSEWHEEL, 120 << 16), WHEEL_UP);
        assert_eq!(event_key(WM_MOUSEWHEEL, (-120i32 as u32) << 16), WHEEL_DOWN);
        assert_eq!(event_key(WM_MOUSEWHEEL, 0), 0);
        assert_eq!(event_key(WM_MOUSEHWHEEL, 120 << 16), WHEEL_RIGHT);
        assert_eq!(
            event_key(WM_MOUSEHWHEEL, (-120i32 as u32) << 16),
            WHEEL_LEFT
        );
        assert_eq!(event_key(WM_MOUSEHWHEEL, 0), 0);
    }

    #[test]
    fn phases_start_on_down_and_distinguish_release_from_cancellation() {
        static GATE: AtomicBool = AtomicBool::new(false);
        let bindings = [bind(
            VK_MBUTTON,
            SIDE,
            Playback::Phases {
                start: 1,
                end: 1,
                interval: 100,
            },
        )];
        let (play, rx) = Trigger::channel(&bindings, mpsc::sync_channel(2).0, &GATE);
        assert!(play.routes[0].immediate());
        play.submit(0, 8);
        let event = rx.try_recv().unwrap();
        assert!(!event.released());
        play.routes[0].release();
        assert!(event.released());
        assert!(!event.cancelled());
        drop(event);
        play.submit(0, 8);
        let second = rx.try_recv().unwrap();
        assert!(!second.released());
        play.routes[0].cancel();
        assert!(second.cancelled());
    }
}
