//! RustPilot v1. Shared Windows-only endpoint. No TCP, shell, files or input events.
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

type Reply = Result<Value, String>;
struct Request {
    action: String,
    args: Value,
    deadline: Instant,
    reply: mpsc::Sender<Reply>,
}

#[derive(Clone)]
pub struct Server(Arc<Mutex<mpsc::Receiver<Request>>>);

impl Server {
    pub fn poll(&self, mut handle: impl FnMut(&str, &Value) -> Reply) {
        while let Some(r) = self.0.lock().ok().and_then(|inbox| inbox.try_recv().ok()) {
            if Instant::now() < r.deadline {
                let _ = r.reply.send(handle(&r.action, &r.args));
            }
        }
    }
}

pub fn start(name: &'static str, wake: impl Fn() + Send + Sync + 'static) -> Server {
    let (tx, rx) = mpsc::sync_channel::<Request>(1);
    let server = Server(Arc::new(Mutex::new(rx)));
    #[cfg(windows)]
    {
        let alive = Arc::downgrade(&server.0);
        let _ = std::thread::Builder::new().name("rustpilot-ipc".into()).spawn(move || {
            let mut listener = None;
            while alive.strong_count() > 0 {
                if listener.is_none() {
                    listener = win::create(name).ok();
                }
                let Some(pipe) = listener.as_ref() else {
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                };
                if !win::accept(pipe) {
                    listener = None;
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                let response = win::receive(pipe).and_then(|input| {
                    let action = input["action"].as_str().ok_or("Action manquante")?;
                    let args = input["args"].as_object().ok_or("Objet args manquant")?;
                    if action == "_ping" {
                        return Ok(json!({"app":name, "protocol":1, "version":env!("CARGO_PKG_VERSION"), "pid":std::process::id()}));
                    }
                    let (reply, result) = mpsc::channel();
                    let delay = Duration::from_secs(8);
                    tx.try_send(Request {
                        action: action.to_owned(), args:Value::Object(args.clone()),
                        deadline: Instant::now() + delay, reply,
                    }).map_err(|_| "Application occupée")?;
                    wake();
                    result.recv_timeout(delay).map_err(|_| "Délai dépassé, vérifier l’état avant de réessayer")?
                });
                let frame = match response {
                    Ok(value) => json!({"ok":true,"data":value}),
                    Err(error) => json!({"ok":false,"error":error}),
                };
                win::respond(pipe, frame);
            }
        });
    }
    #[cfg(not(windows))]
    let _ = (name, wake, tx, Duration::ZERO, json!(null));
    server
}

#[cfg(windows)]
mod win {
    use serde_json::Value;
    use std::{
        ffi::c_void,
        fs::File,
        io::{self, Read, Write},
        os::windows::io::{AsRawHandle, FromRawHandle, RawHandle},
        ptr, thread,
        time::{Duration, Instant},
    };

    #[repr(C)]
    struct Security {
        size: u32,
        descriptor: *mut c_void,
        inherit: i32,
    }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            text: *const u16,
            revision: u32,
            out: *mut *mut c_void,
            len: *mut u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateNamedPipeW(
            name: *const u16,
            access: u32,
            mode: u32,
            instances: u32,
            output: u32,
            input: u32,
            timeout: u32,
            security: *const Security,
        ) -> RawHandle;
        fn ConnectNamedPipe(pipe: RawHandle, overlap: *mut c_void) -> i32;
        fn DisconnectNamedPipe(pipe: RawHandle) -> i32;
        fn PeekNamedPipe(
            pipe: RawHandle,
            buf: *mut u8,
            len: u32,
            read: *mut u32,
            bytes: *mut u32,
            left: *mut u32,
        ) -> i32;
        fn LocalFree(handle: *mut c_void) -> *mut c_void;
        fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
        fn GetNamedPipeClientSessionId(pipe: RawHandle, session: *mut u32) -> i32;
    }
    const MAX_REQUEST: u32 = 128 * 1024;
    const MAX_REPLY: usize = 2 * 1024 * 1024;
    pub fn create(app: &str) -> io::Result<File> {
        let mut session = 0;
        // SAFETY: Standard Win32 calls, valid output buffers, null-terminated strings.
        if unsafe { ProcessIdToSessionId(std::process::id(), &mut session) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let name: Vec<u16> = format!(r"\\.\pipe\RustPilot.v1.{session}.{app}")
            .encode_utf16()
            .chain([0])
            .collect();
        // Protected DACL: owner only. Reject remote clients, low-integrity writes and second servers.
        let sddl: Vec<u16> = "D:P(A;;GA;;;OW)S:(ML;;NW;;;ME)"
            .encode_utf16()
            .chain([0])
            .collect();
        let mut descriptor = ptr::null_mut();
        // SAFETY: descriptor allocated by Windows and freed immediately after CreateNamedPipeW.
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut descriptor,
                ptr::null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let sa = Security {
                size: std::mem::size_of::<Security>() as u32,
                descriptor,
                inherit: 0,
            };
            let h = CreateNamedPipeW(
                name.as_ptr(),
                0x80003,
                8,
                1,
                (MAX_REPLY + 4) as u32,
                MAX_REQUEST + 4,
                1000,
                &sa,
            );
            let error = io::Error::last_os_error();
            LocalFree(descriptor);
            if h as isize == -1 {
                Err(error)
            } else {
                Ok(File::from_raw_handle(h))
            }
        }
    }
    pub fn accept(pipe: &File) -> bool {
        // SAFETY: the File owns the synchronous pipe for this entire thread.
        unsafe {
            ConnectNamedPipe(pipe.as_raw_handle(), ptr::null_mut()) != 0
                || io::Error::last_os_error().raw_os_error() == Some(535)
        }
    }
    fn read(mut pipe: &File, mut buf: &mut [u8]) -> io::Result<()> {
        let end = Instant::now() + Duration::from_secs(2);
        let mut available = 0;
        loop {
            // SAFETY: peek only the byte count; no competing reader.
            if unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &mut available,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if Instant::now() >= end {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if available == 0 {
                thread::sleep(Duration::from_millis(3));
                continue;
            }
            let n = (available as usize).min(buf.len());
            pipe.read_exact(&mut buf[..n])?;
            buf = &mut buf[n..];
            if buf.is_empty() {
                return Ok(());
            }
        }
    }
    pub fn receive(pipe: &File) -> Result<Value, String> {
        let (mut owner, mut peer) = (0, 0);
        // SAFETY: both output pointers live through the synchronous calls.
        if unsafe {
            ProcessIdToSessionId(std::process::id(), &mut owner) == 0
                || GetNamedPipeClientSessionId(pipe.as_raw_handle(), &mut peer) == 0
        } || owner != peer
        {
            return Err("Session Windows différente".into());
        }
        let mut header = [0; 4];
        read(pipe, &mut header).map_err(|_| "En-tête absent")?;
        let n = u32::from_le_bytes(header);
        if !(2..=MAX_REQUEST).contains(&n) {
            return Err("Taille de requête invalide".into());
        }
        let mut buf = vec![0; n as usize];
        read(pipe, &mut buf).map_err(|_| "Requête tronquée")?;
        serde_json::from_slice(&buf).map_err(|_| "JSON invalide".into())
    }
    pub fn respond(mut pipe: &File, value: Value) {
        let mut bytes = value.to_string().into_bytes();
        if bytes.len() > MAX_REPLY {
            bytes = br#"{"ok":false,"error":"Trop de donnees, reduire la selection"}"#.to_vec()
        }
        if pipe
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .and_then(|_| pipe.write_all(&bytes))
            .is_ok()
        {
            // Wait for acknowledgement before disconnecting, with a bounded timeout.
            let _ = read(pipe, &mut [0]);
        }
        // SAFETY: no pending asynchronous calls.
        unsafe {
            DisconnectNamedPipe(pipe.as_raw_handle());
        }
    }
}
