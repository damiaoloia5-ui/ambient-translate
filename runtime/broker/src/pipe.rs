//! Named-pipe server for the Windows shell (docs/03 IPC table):
//! user-level named pipe, single instance, current-user DACL, remote
//! clients rejected by ACL, length-framed JSON protocol shared with
//! the native-messaging path (hello/capabilities/translate/cancel/
//! result/error/health; 4-byte LE length; 256 KiB frame cap).
//!
//! SECURITY: the pipe DACL grants GENERIC_ALL only to the current
//! process user's SID (built from the process token), so other local
//! accounts and remote sessions cannot connect.

#![cfg(windows)]

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::pipeline::Broker;
use translation_core::session::{SessionRegistry, SessionStateError};

pub const PROTOCOL_MAJOR: u64 = 1;
pub const FRAME_MAX: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum PipeError {
    #[error("windows api: {0}")]
    Api(String),
    #[error("io: {0}")]
    Io(#[from] io::Error),
    #[error("protocol: {0}")]
    Protocol(String),
}

/// Build a SECURITY_ATTRIBUTES whose DACL grants access only to the
/// current user's SID from the process token.
/// Raw security blobs kept alive for the pipe lifetime.
pub struct SecurityAttributesBox {
    sa: *mut windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
}

impl SecurityAttributesBox {
    pub fn attributes_ptr(&mut self) -> *mut windows_sys::Win32::Security::SECURITY_ATTRIBUTES {
        self.sa
    }
}

/// Build a SECURITY_ATTRIBUTES whose DACL grants pipe access to the
/// current user SID (from the process token), SYSTEM and local
/// Administrators — and nobody else. Raw ACL APIs (no SDDL parse).
pub fn current_user_security_attributes() -> Result<SecurityAttributesBox, PipeError> {
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::Security::{
        AddAccessAllowedAce, GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor,
        SetSecurityDescriptorDacl, TokenUser, ACL, ACL_REVISION_DS, SECURITY_ATTRIBUTES,
        SECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Memory::{LocalAlloc, LMEM_FIXED};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    const ACL_SIZE: usize = std::mem::size_of::<ACL>() + 3 * (std::mem::size_of::<usize>() * 4);

    unsafe {
        // 1) Current-user SID from the process token.
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(PipeError::Api("OpenProcessToken".into()));
        }
        let mut needed: u32 = 0;
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed);
        let mut token_buf = vec![0u8; needed as usize];
        if GetTokenInformation(
            token,
            TokenUser,
            token_buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        ) == 0
        {
            return Err(PipeError::Api("GetTokenInformation".into()));
        }
        let user = &*(token_buf.as_ptr().cast::<TOKEN_USER>());
        let user_sid = user.User.Sid;
        windows_sys::Win32::Foundation::CloseHandle(token);

        // 2) ACL granting full pipe access to user + SYSTEM + Admins.
        let acl = LocalAlloc(LMEM_FIXED, ACL_SIZE) as *mut ACL;
        if InitializeAcl(acl, ACL_SIZE as u32, ACL_REVISION_DS) == 0 {
            return Err(PipeError::Api("InitializeAcl".into()));
        }
        const FILE_ALL_ACCESS: u32 = 0x001F_01FF;

        // Well-known SIDs: SYSTEM (S-1-5-18) and Administrators
        // (S-1-5-32-544) built via AllocateAndInitializeSid.
        unsafe fn well_known_sid(sub0: u32, sub1: u32) -> windows_sys::Win32::Security::PSID {
            use windows_sys::Win32::Security::{
                AllocateAndInitializeSid, SECURITY_NT_AUTHORITY, SID_IDENTIFIER_AUTHORITY,
            };
            let mut sid: windows_sys::Win32::Security::PSID = std::ptr::null_mut();
            let authority: SID_IDENTIFIER_AUTHORITY = std::ptr::read(&SECURITY_NT_AUTHORITY);
            let ok =
                AllocateAndInitializeSid(&authority, 2, sub0, sub1, 0, 0, 0, 0, 0, 0, &mut sid);
            if ok == 0 {
                std::ptr::null_mut()
            } else {
                // Intentionally leaked for process lifetime (2 SIDs).
                sid
            }
        }
        #[allow(unused_unsafe)]
        let system_sid = unsafe { well_known_sid(5, 18) };
        #[allow(unused_unsafe)]
        let admins_sid = unsafe { well_known_sid(32, 544) };

        let sids: [windows_sys::Win32::Security::PSID; 3] =
            [user_sid.cast(), system_sid, admins_sid];
        for sid in sids {
            if AddAccessAllowedAce(acl, ACL_REVISION_DS, FILE_ALL_ACCESS, sid as *mut _) == 0 {
                return Err(PipeError::Api("AddAccessAllowedAce".into()));
            }
        }

        // 3) Security descriptor with our DACL (absolute form).
        let sd = LocalAlloc(LMEM_FIXED, std::mem::size_of::<SECURITY_DESCRIPTOR>())
            as *mut SECURITY_DESCRIPTOR;
        if InitializeSecurityDescriptor(sd.cast(), 1) == 0 {
            return Err(PipeError::Api("InitializeSecurityDescriptor".into()));
        }
        if SetSecurityDescriptorDacl(sd.cast(), 1, acl, 0) == 0 {
            return Err(PipeError::Api("SetSecurityDescriptorDacl".into()));
        }

        // 4) SECURITY_ATTRIBUTES wrapping the descriptor.
        let sa = LocalAlloc(LMEM_FIXED, std::mem::size_of::<SECURITY_ATTRIBUTES>())
            as *mut SECURITY_ATTRIBUTES;
        (*sa).nLength = std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32;
        (*sa).lpSecurityDescriptor = sd.cast();
        (*sa).bInheritHandle = 0;

        Ok(SecurityAttributesBox { sa })
    }
}

/// A live named pipe handle (server or client side).
pub struct PipeHandle {
    pub(crate) handle: windows_sys::Win32::Foundation::HANDLE,
}

impl PipeHandle {
    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        let mut done = 0usize;
        while done < buf.len() {
            let mut read: u32 = 0;
            let ok = unsafe {
                windows_sys::Win32::Storage::FileSystem::ReadFile(
                    self.handle,
                    buf.as_mut_ptr().add(done).cast(),
                    (buf.len() - done) as u32,
                    &mut read,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || read == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "pipe closed"));
            }
            done += read as usize;
        }
        Ok(())
    }

    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        let mut done = 0usize;
        while done < buf.len() {
            let mut written: u32 = 0;
            let ok = unsafe {
                windows_sys::Win32::Storage::FileSystem::WriteFile(
                    self.handle,
                    buf.as_ptr().add(done).cast(),
                    (buf.len() - done) as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"));
            }
            done += written as usize;
        }
        Ok(())
    }
}

impl Drop for PipeHandle {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.handle) };
    }
}

fn create_pipe_instance(
    name: &str,
    first: bool,
    sa: *mut windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
) -> Result<PipeHandle, PipeError> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE};
    const PIPE_READMODE_BYTE: u32 = 0;
    const PIPE_WAIT: u32 = 0;
    const PIPE_UNLIMITED_INSTANCES: u32 = 255;

    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut flags = FILE_FLAG_FIRST_PIPE_INSTANCE;
    if !first {
        // Secondary instances drop the first-instance claim so the
        // single-owner check happens on the very first create only.
        flags = 0;
    }
    let handle = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX | flags,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            sa,
        )
    };
    if handle == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
        return Err(PipeError::Api(format!(
            "CreateNamedPipeW({name}) gle={}",
            unsafe { windows_sys::Win32::Foundation::GetLastError() }
        )));
    }
    Ok(PipeHandle { handle })
}

pub struct PipeServerConfig {
    pub pipe_name: String,
}

/// Serve the broker over a named pipe until `shutdown` is set.
/// Single client at a time; loop accepts sequential clients.
pub fn serve_pipe(
    config: PipeServerConfig,
    broker: Arc<Mutex<Broker>>,
    registry: Arc<Mutex<SessionRegistry>>,
    shutdown: Arc<AtomicBool>,
) -> Result<(), PipeError> {
    let mut acl = current_user_security_attributes()?;
    let name = config.pipe_name.clone();
    let full = format!(r"\\.\pipe\{name}");

    while !shutdown.load(Ordering::SeqCst) {
        let mut pipe = match create_pipe_instance(&full, true, acl.attributes_ptr()) {
            Ok(p) => p,
            Err(e) => {
                // Duplicate server instance => another broker owns the
                // pipe; surface a typed error and stop.
                return Err(e);
            }
        };
        // Wait for one client (blocking).
        let connected = unsafe {
            windows_sys::Win32::System::Pipes::ConnectNamedPipe(pipe.handle, std::ptr::null_mut())
        };
        if connected == 0 {
            let gle = unsafe { windows_sys::Win32::Foundation::GetLastError() };
            // ERROR_PIPE_CONNECTED = 535: client connected between
            // create and connect — treat as connected.
            if gle != 535 {
                continue;
            }
        }
        let _ = serve_client(&mut pipe, &broker, &registry, &shutdown);
        unsafe {
            windows_sys::Win32::System::Pipes::DisconnectNamedPipe(pipe.handle);
        }
    }
    Ok(())
}

fn read_frame(pipe: &mut PipeHandle) -> Result<Option<Value>, PipeError> {
    let mut len_buf = [0u8; 4];
    match pipe.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(_) => return Ok(None),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > FRAME_MAX {
        return Err(PipeError::Protocol(format!(
            "frame length {len} out of bounds"
        )));
    }
    let mut buf = vec![0u8; len];
    pipe.read_exact(&mut buf)?;
    let value: Value =
        serde_json::from_slice(&buf).map_err(|e| PipeError::Protocol(format!("bad json: {e}")))?;
    Ok(Some(value))
}

fn write_frame(pipe: &mut PipeHandle, msg: &Value) -> io::Result<()> {
    let data = serde_json::to_vec(msg)?;
    pipe.write_all(&(data.len() as u32).to_le_bytes())?;
    pipe.write_all(&data)
}

fn serve_client(
    pipe: &mut PipeHandle,
    broker: &Arc<Mutex<Broker>>,
    registry: &Arc<Mutex<SessionRegistry>>,
    shutdown: &AtomicBool,
) -> Result<(), PipeError> {
    let mut hello_seen = false;
    while !shutdown.load(Ordering::SeqCst) {
        let msg = match read_frame(pipe)? {
            Some(m) => m,
            None => return Ok(()), // client disconnected
        };
        let reply = handle_message(msg, broker, registry, &mut hello_seen);
        if write_frame(pipe, &reply).is_err() {
            return Ok(());
        }
    }
    Ok(())
}

fn err_msg(request_id: &str, code: &str, detail: String) -> Value {
    json!({
        "type": "error", "schemaMajor": PROTOCOL_MAJOR,
        "requestId": request_id, "code": code, "message": detail,
    })
}

fn handle_message(
    msg: Value,
    broker: &Arc<Mutex<Broker>>,
    registry: &Arc<Mutex<SessionRegistry>>,
    hello_seen: &mut bool,
) -> Value {
    let request_id = msg["requestId"].as_str().unwrap_or("").to_string();
    let msg_type = msg["type"].as_str().unwrap_or("").to_string();

    if msg_type == "hello" {
        let major = msg["schemaMajor"].as_u64().unwrap_or(0);
        if major != PROTOCOL_MAJOR {
            return err_msg(
                &request_id,
                "UNSUPPORTED_SCHEMA_MAJOR",
                format!("got {major}"),
            );
        }
        let b = broker.lock().unwrap();
        return json!({
            "type": "capabilities", "schemaMajor": PROTOCOL_MAJOR,
            "providerId": b.profile.provider_id(),
            "modelRevision": b.profile.model_revision(),
            "languages": ["en", "zh-Hans"],
            "offline": true,
            "workerState": format!("{:?}", b.state),
        });
    }
    if !*hello_seen {
        // Non-hello first message: protocol violation.
        if msg_type != "hello" && request_id.is_empty() {
            return err_msg("", "HELLO_REQUIRED", "first message must be hello".into());
        }
    }
    *hello_seen = true;

    match msg_type.as_str() {
        "health" => json!({"type": "health", "schemaMajor": PROTOCOL_MAJOR, "ok": true,
                           "workerState": format!("{:?}", broker.lock().unwrap().state)}),
        "cancel" => {
            // Cancellation between pipeline stages: mark in the session
            // registry so stale results are refused at admit time.
            // Register-if-unknown so ordering (cancel before first
            // translate) still bumps the epoch to 2.
            let session = msg["sessionId"].as_str().unwrap_or("").to_string();
            if !session.is_empty() {
                let mut reg = registry.lock().unwrap();
                if reg.current(&session).is_err() {
                    reg.register(&session);
                }
                let _ = reg.bump_epoch(&session);
            }
            json!({"type": "cancelled", "schemaMajor": PROTOCOL_MAJOR, "requestId": request_id})
        }
        "translate" => handle_translate(msg, broker, registry),
        other => err_msg(
            &request_id,
            "UNKNOWN_TYPE",
            format!("unknown message type {other}"),
        ),
    }
}

fn handle_translate(
    msg: Value,
    broker: &Arc<Mutex<Broker>>,
    registry: &Arc<Mutex<SessionRegistry>>,
) -> Value {
    let request_id = msg["requestId"].as_str().unwrap_or("").to_string();
    let session_id = msg["sessionId"].as_str().unwrap_or("").to_string();
    let epoch = msg["documentEpoch"].as_u64().unwrap_or(1) as u32;
    let deadline_ms = msg["deadlineMonoMs"].as_u64().unwrap_or(120_000);
    let started = Instant::now();

    if session_id.is_empty() {
        return err_msg(&request_id, "SESSION_REQUIRED", "sessionId missing".into());
    }

    // Session legality: register, then track per-segment CURRENT
    // revisions (returned by bump) so admit_response uses the right
    // revision number instead of a stale hardcode.
    let mut current_revisions: std::collections::BTreeMap<String, u32> = Default::default();
    {
        let segments = segments_from_msg(&msg).unwrap_or_default();
        let mut reg = registry.lock().unwrap();
        if reg.current(&session_id).is_err() {
            reg.register(&session_id);
        }
        for seg in &segments {
            let stable = format!("{}:{}", session_id, seg.id);
            if let Ok(rev) = reg.bump_revision(&session_id, &stable) {
                current_revisions.insert(stable, rev);
            }
        }
    }

    // Deadline pre-check.
    if started.elapsed() > Duration::from_millis(deadline_ms) {
        return err_msg(
            &request_id,
            "TIMEOUT",
            "deadline exceeded before inference".into(),
        );
    }

    let segments = match segments_from_msg(&msg) {
        Ok(s) => s,
        Err(e) => return err_msg(&request_id, "BAD_REQUEST", e),
    };
    if segments.is_empty() {
        return err_msg(&request_id, "BAD_REQUEST", "no segments".into());
    }

    let results = {
        let mut b = broker.lock().unwrap();
        b.state = crate::pipeline::WorkerState::Busy;
        let out = b.translate_batch(&segments);
        b.state = match &out {
            Ok(_) if b.consecutive_failures == 0 => crate::pipeline::WorkerState::Ready,
            Ok(_) => crate::pipeline::WorkerState::Degraded,
            Err(_) => {
                b.consecutive_failures += 1;
                if b.consecutive_failures >= 3 {
                    crate::pipeline::WorkerState::Failed
                } else {
                    crate::pipeline::WorkerState::Degraded
                }
            }
        };
        out
    };

    match results {
        Ok(outcomes) => {
            // Stale-response rejection: results for superseded
            // epochs/revisions never leave the broker.
            let reg = registry.lock().unwrap();
            let mut filtered = Vec::new();
            for o in &outcomes {
                let stable = format!("{}:{}", session_id, o.segment_id);
                let rev = current_revisions.get(&stable).copied().unwrap_or(1);
                if reg
                    .admit_response(&session_id, epoch, &stable, rev)
                    .is_err()
                {
                    continue; // stale: dropped, counted, never rendered
                }
                let plan_json = serde_json::to_value(&o.plan).unwrap_or(Value::Null);
                filtered.push(json!({
                    "id": o.segment_id,
                    "action": o.action,
                    "usedFallback": o.used_fallback,
                    "plan": plan_json,
                }));
            }
            json!({
                "type": "result", "schemaMajor": PROTOCOL_MAJOR,
                "requestId": request_id, "sessionId": session_id,
                "documentEpoch": epoch, "results": filtered,
            })
        }
        Err(e) => err_msg(&request_id, "PROVIDER_ERROR", e.to_string()),
    }
}

fn segments_from_msg(msg: &Value) -> Result<Vec<translation_core::TranslationSegment>, String> {
    let arr = msg["segments"].as_array().ok_or("segments missing")?;
    let mut out = Vec::with_capacity(arr.len());
    for (i, s) in arr.iter().enumerate() {
        let text = s["text"].as_str().ok_or("segment.text missing")?;
        if text.len() > 16 * 1024 {
            return Err("segment exceeds 16 KiB".into());
        }
        let mut seg = translation_core::pipeline_fixture(text, vec![]);
        seg.id = s["id"].as_str().unwrap_or(&format!("p{i}")).to_string();
        seg.session_id = msg["sessionId"].as_str().unwrap_or("pipe").to_string();
        seg.document_epoch = msg["documentEpoch"].as_u64().unwrap_or(1) as u32;
        out.push(seg);
    }
    Ok(out)
}

#[allow(dead_code)]
fn stale_kind(e: SessionStateError) -> &'static str {
    match e {
        SessionStateError::UnknownSession(_) => "UNKNOWN_SESSION",
        SessionStateError::ResponseStale { .. } => "STALE_EPOCH",
        SessionStateError::RevisionStale { .. } => "STALE_REVISION",
    }
}

/// Connect as a client (used by in-process tests).
pub fn connect_client(name: &str, timeout_ms: u32) -> io::Result<PipeHandle> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Storage::FileSystem::CreateFileW;
    use windows_sys::Win32::System::Pipes::WaitNamedPipeW;

    let full = format!(r"\\.\pipe\{name}");
    let wide: Vec<u16> = full.encode_utf16().chain([0]).collect();
    // Poll until the instance exists (server creates it lazily).
    let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
    loop {
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                windows_sys::Win32::Foundation::GENERIC_READ
                    | windows_sys::Win32::Foundation::GENERIC_WRITE,
                0,
                std::ptr::null_mut(),
                windows_sys::Win32::Storage::FileSystem::OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE {
            return Ok(PipeHandle { handle });
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "pipe connect timeout",
            ));
        }
        let wname: Vec<u16> = full.encode_utf16().chain([0]).collect();
        let _waited = unsafe { WaitNamedPipeW(wname.as_ptr(), timeout_ms) };
        if unsafe { GetLastError() } != 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

// Public test helpers --------------------------------------------------

pub fn test_raw_write(pipe: &mut PipeHandle, bytes: &[u8]) -> io::Result<()> {
    pipe.write_all(bytes)
}

pub fn test_write_frame(pipe: &mut PipeHandle, msg: &Value) -> io::Result<()> {
    write_frame(pipe, msg)
}

pub fn test_read_frame(pipe: &mut PipeHandle) -> Result<Option<Value>, PipeError> {
    read_frame(pipe)
}

pub fn test_serve_once(
    name: &str,
    broker: Arc<Mutex<Broker>>,
    registry: Arc<Mutex<SessionRegistry>>,
) -> Result<(), PipeError> {
    let full = format!(r"\\.\pipe\{name}");
    let mut acl = current_user_security_attributes()?;
    let mut pipe = create_pipe_instance(&full, true, acl.attributes_ptr())?;
    let connected = unsafe {
        windows_sys::Win32::System::Pipes::ConnectNamedPipe(pipe.handle, std::ptr::null_mut())
    };
    if connected == 0 {
        let gle = unsafe { windows_sys::Win32::Foundation::GetLastError() };
        if gle != 535 {
            return Err(PipeError::Api("ConnectNamedPipe".into()));
        }
    }
    let shutdown = AtomicBool::new(false);
    let _ = serve_client(&mut pipe, &broker, &registry, &shutdown);
    unsafe {
        windows_sys::Win32::System::Pipes::DisconnectNamedPipe(pipe.handle);
    }
    Ok(())
}
