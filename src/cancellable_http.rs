//! A request owns its TLS sockets: cancellation shuts down only those sockets.
use crate::scan_task::{Cancellation, SocketGuard, CANCELLED};
use std::{
    fmt,
    io::{Read, Write},
    net::TcpStream,
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use ureq::{ReadWrite, TlsConnector};

struct Connector {
    inner: Arc<ureq::rustls::ClientConfig>,
    token: Cancellation,
}
struct Stream {
    inner: Box<dyn ReadWrite>,
    _guard: Option<SocketGuard>,
    token: Cancellation,
    poll_socket: bool,
}
impl Stream {
    fn check(&self) -> std::io::Result<()> {
        self.token
            .check()
            .map_err(|message| std::io::Error::new(std::io::ErrorKind::ConnectionAborted, message))
    }

    fn io<T>(
        &mut self,
        read: bool,
        mut action: impl FnMut(&mut dyn ReadWrite) -> std::io::Result<T>,
    ) -> std::io::Result<T> {
        self.check()?;
        if !self.poll_socket || self.inner.socket().is_none() {
            let result = action(self.inner.as_mut());
            self.check()?;
            return result;
        }
        let socket = self.inner.socket().unwrap();
        let timeout = if read {
            socket.read_timeout()?
        } else {
            socket.write_timeout()?
        };
        let deadline = timeout.and_then(|limit| Instant::now().checked_add(limit));
        // A bounded socket wait guarantees a pending Windows read/write also
        // observes cancellation. Keep the caller's original request deadline.
        let result = (|| loop {
            self.check()?;
            let remaining = deadline.map(|end| end.saturating_duration_since(Instant::now()));
            if remaining.is_some_and(|left| left.is_zero()) {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            let step = remaining
                .unwrap_or(Duration::from_millis(200))
                .min(Duration::from_millis(200));
            let socket = self.inner.socket().unwrap();
            if read {
                socket.set_read_timeout(Some(step))?;
            } else {
                socket.set_write_timeout(Some(step))?;
            }
            match action(self.inner.as_mut()) {
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue
                }
                value => return value,
            }
        })();
        let socket = self.inner.socket().unwrap();
        if read {
            let _ = socket.set_read_timeout(timeout);
        } else {
            let _ = socket.set_write_timeout(timeout);
        }
        self.check()?;
        result
    }
}
impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CancellableTlsStream")
    }
}
impl Read for Stream {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.io(true, |io| io.read(b))
    }
}
impl Write for Stream {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.io(false, |io| io.write(b))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.io(false, |io| io.flush())
    }
}
impl ReadWrite for Stream {
    fn socket(&self) -> Option<&TcpStream> {
        self.inner.socket()
    }
}
impl TlsConnector for Connector {
    fn connect(
        &self,
        name: &str,
        io: Box<dyn ReadWrite>,
    ) -> Result<Box<dyn ReadWrite>, ureq::Error> {
        self.token
            .check()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::ConnectionAborted, e))?;
        let guard = io
            .socket()
            .map(|s| self.token.socket_guard(s))
            .transpose()?;
        // Gate raw socket I/O too: TLS and read_exact may retry Interrupted.
        // Cancellation is terminal and must not start another read/write.
        let io = Box::new(Stream {
            inner: io,
            _guard: None,
            token: self.token.clone(),
            poll_socket: true,
        });
        let stream = self.inner.connect(name, io)?;
        Ok(Box::new(Stream {
            inner: stream,
            _guard: guard,
            token: self.token.clone(),
            poll_socket: false,
        }))
    }
}
#[allow(deprecated)] // Match ureq 2's default TLS provider and validated protocol versions.
fn config(roots: ureq::rustls::RootCertStore) -> Arc<ureq::rustls::ClientConfig> {
    Arc::new(
        ureq::rustls::ClientConfig::builder_with_provider(
            ureq::rustls::crypto::ring::default_provider().into(),
        )
        .with_protocol_versions(&[&ureq::rustls::version::TLS12, &ureq::rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn socket_polling_keeps_waiting_for_valid_data_and_restores_the_original_timeout() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_millis(550));
            socket.write_all(b"OK").unwrap();
        });
        let socket = TcpStream::connect(address).unwrap();
        let timeout = Some(Duration::from_secs(5));
        socket.set_read_timeout(timeout).unwrap();
        let mut stream = Stream {
            inner: Box::new(socket),
            _guard: None,
            token: Cancellation::default(),
            poll_socket: true,
        };
        let mut reply = [0; 2];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(&reply, b"OK");
        assert_eq!(stream.socket().unwrap().read_timeout().unwrap(), timeout);
        server.join().unwrap();
    }
    #[test]
    fn cancellation_is_terminal_even_when_windows_io_reports_interrupted() {
        struct InterruptingIo(Cancellation, usize);
        impl fmt::Debug for InterruptingIo {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("InterruptingIo")
            }
        }
        impl Read for InterruptingIo {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                self.1 += 1;
                assert_eq!(self.1, 1, "read_exact must not retry a cancelled request");
                self.0.cancel();
                Err(std::io::ErrorKind::Interrupted.into())
            }
        }
        impl Write for InterruptingIo {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                panic!("No writes after cancellation")
            }
            fn flush(&mut self) -> std::io::Result<()> {
                panic!("No flush after cancellation")
            }
        }
        impl ReadWrite for InterruptingIo {
            fn socket(&self) -> Option<&TcpStream> {
                None
            }
        }
        let token = Cancellation::default();
        let mut stream = Stream {
            inner: Box::new(InterruptingIo(token.clone(), 0)),
            _guard: None,
            token,
            poll_socket: false,
        };
        assert_eq!(
            stream.read_exact(&mut [0]).unwrap_err().kind(),
            std::io::ErrorKind::ConnectionAborted
        );
        assert_eq!(
            stream.write(b"late request").unwrap_err().kind(),
            std::io::ErrorKind::ConnectionAborted
        );
        assert_eq!(
            stream.flush().unwrap_err().kind(),
            std::io::ErrorKind::ConnectionAborted
        );
    }
    #[test]
    #[allow(deprecated)]
    fn cancellation_closes_the_inflight_tls_socket_and_returns_promptly() {
        use ureq::rustls::{
            self,
            pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
        };
        let cert =
            CertificateDer::from(include_bytes!("../tests/fixtures/cancel-test-cert.der").to_vec());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
            include_bytes!("../tests/fixtures/cancel-test-key.der").to_vec(),
        ));
        let server_config = rustls::ServerConfig::builder_with_provider(
            rustls::crypto::ring::default_provider().into(),
        )
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.clone()], key)
        .unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (closed_tx, closed_rx) = std::sync::mpsc::channel();
        let (worker_tx, worker_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let (socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(15)))
                .unwrap();
            let mut stream = rustls::StreamOwned::new(
                rustls::ServerConnection::new(Arc::new(server_config)).unwrap(),
                socket,
            );
            let mut request = Vec::new();
            let mut byte = [0u8; 1];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            ready_tx.send(()).unwrap();
            // Inspect TCP closure directly; no further TLS application-data
            // processing is required after the HTTP request has been received.
            let closed = match stream.sock.read(&mut byte) {
                Ok(0) => true,
                Err(e) => {
                    e.kind() != std::io::ErrorKind::TimedOut
                        && e.kind() != std::io::ErrorKind::WouldBlock
                }
                _ => false,
            };
            closed_tx.send(closed).unwrap();
        });
        let mut roots = rustls::RootCertStore::empty();
        roots
            .add(CertificateDer::from(
                include_bytes!("../tests/fixtures/cancel-test-root.der").to_vec(),
            ))
            .unwrap();
        let token = Cancellation::default();
        let child = token.clone();
        let client = std::thread::spawn(move || {
            run(&child, move |t| {
                let agent = ureq::AgentBuilder::new()
                    .max_idle_connections(0)
                    .tls_connector(Arc::new(Connector {
                        inner: config(roots),
                        token: t,
                    }))
                    .build();
                let result = agent
                    .get(&format!("https://127.0.0.1:{port}/slow"))
                    .timeout(Duration::from_secs(15))
                    .call();
                let _ = worker_tx.send(());
                result
            })
        });
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(
            token.active_sockets(),
            1,
            "The request must own a registered TLS socket"
        );
        let start = std::time::Instant::now();
        token.cancel();
        assert!(client.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_secs(1));
        worker_rx
            .recv_timeout(Duration::from_secs(3))
            .expect("HTTP worker must exit after cancellation");
        assert!(
            closed_rx.recv_timeout(Duration::from_secs(3)).unwrap(),
            "The TLS socket stayed open after cancellation"
        );
        server.join().unwrap();
    }
}
pub fn agent(token: &Cancellation) -> ureq::Agent {
    static TLS: OnceLock<Arc<ureq::rustls::ClientConfig>> = OnceLock::new();
    let inner = TLS
        .get_or_init(|| {
            config(ureq::rustls::RootCertStore {
                roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
            })
        })
        .clone();
    ureq::AgentBuilder::new()
        .max_idle_connections(0)
        .timeout_connect(Duration::from_secs(10))
        .tls_connector(Arc::new(Connector {
            inner,
            token: token.clone(),
        }))
        .build()
}
pub fn run<T: Send + 'static>(
    token: &Cancellation,
    work: impl FnOnce(Cancellation) -> T + Send + 'static,
) -> Result<T, String> {
    token.check()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let child = token.clone();
    std::thread::Builder::new()
        .name("gemini-http".into())
        .spawn(move || {
            let value = crate::gemini_jobs::with_token(&child, || work(child.clone()));
            let _ = tx.send(value);
        })
        .map_err(|_| "Không tạo được tác vụ kết nối Gemini.".to_string())?;
    loop {
        token.check()?;
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(value) => {
                token.check()?;
                return Ok(value);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => {
                return Err(if token.is_cancelled() {
                    CANCELLED.into()
                } else {
                    "Kết nối Gemini bị gián đoạn.".into()
                })
            }
        }
    }
}
