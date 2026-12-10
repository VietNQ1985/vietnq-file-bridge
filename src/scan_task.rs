//! Cooperative cancellation plus best-effort interruption of this task's own I/O.
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    io::{Read, Write},
    net::{Shutdown, TcpStream},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::{
        Threading::{GetCurrentThreadId, OpenThread, THREAD_TERMINATE},
        IO::CancelSynchronousIo,
    },
};
pub const CANCELLED: &str = "Đã hủy quét";
#[derive(Clone, Default)]
pub struct Cancellation(Arc<State>);
#[derive(Default)]
struct State {
    cancelled: AtomicBool,
    threads: Mutex<HashMap<String, isize>>,
    sockets: Mutex<HashMap<String, TcpStream>>,
    ocr: rapidocr_core::OcrCancellationToken,
}
pub struct SocketGuard {
    token: Cancellation,
    key: String,
}
impl Drop for SocketGuard {
    fn drop(&mut self) {
        self.token.0.sockets.lock().remove(&self.key);
    }
}
pub struct IoGuard {
    token: Cancellation,
    key: String,
}
impl Drop for IoGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.token.0.threads.lock().remove(&self.key) {
            unsafe {
                let _ = CloseHandle(HANDLE(handle as *mut _));
            }
        }
    }
}
impl Cancellation {
    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Acquire)
    }
    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::Release);
        self.0.ocr.cancel();
        for (_, socket) in self.0.sockets.lock().drain() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        // Held until calls return, so a removed/reused thread handle is never targeted.
        for &raw in self.0.threads.lock().values() {
            unsafe {
                let _ = CancelSynchronousIo(HANDLE(raw as *mut _));
            }
        }
    }
    pub fn ocr_token(&self) -> &rapidocr_core::OcrCancellationToken {
        &self.0.ocr
    }
    #[cfg(test)]
    pub fn active_sockets(&self) -> usize {
        self.0.sockets.lock().len()
    }
    pub fn socket_guard(&self, stream: &TcpStream) -> std::io::Result<SocketGuard> {
        let socket = stream.try_clone()?;
        let key = uuid::Uuid::new_v4().to_string();
        let mut sockets = self.0.sockets.lock();
        if self.is_cancelled() {
            let _ = socket.shutdown(Shutdown::Both);
        } else {
            sockets.insert(key.clone(), socket);
        }
        Ok(SocketGuard {
            token: self.clone(),
            key,
        })
    }
    pub fn io_guard(&self) -> IoGuard {
        let key = uuid::Uuid::new_v4().to_string();
        if let Ok(handle) = unsafe { OpenThread(THREAD_TERMINATE, false, GetCurrentThreadId()) } {
            self.0.threads.lock().insert(key.clone(), handle.0 as isize);
        }
        IoGuard {
            token: self.clone(),
            key,
        }
    }
    pub fn copy(&self, source: &Path, destination: &Path) -> Result<(), String> {
        self.check()?;
        let _io = self.io_guard();
        let mut input = std::fs::File::open(source).map_err(|e| e.to_string())?;
        let mut output = std::fs::File::create(destination).map_err(|e| e.to_string())?;
        let mut bytes = vec![0u8; 256 * 1024];
        loop {
            self.check()?;
            let count = input.read(&mut bytes).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            self.check()?;
            output
                .write_all(&bytes[..count])
                .map_err(|e| e.to_string())?;
        }
        self.check()
    }
}
