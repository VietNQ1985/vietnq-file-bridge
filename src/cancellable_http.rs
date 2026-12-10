//! A request owns its TLS sockets: cancellation shuts down only those sockets.
use crate::scan_task::{Cancellation, SocketGuard, CANCELLED};
use std::{
    fmt,
    io::{Read, Write},
    net::TcpStream,
    sync::{Arc, OnceLock},
    time::Duration,
};
use ureq::{ReadWrite, TlsConnector};

struct Connector {
    inner: Arc<ureq::rustls::ClientConfig>,
    token: Cancellation,
}
struct Stream {
    inner: Box<dyn ReadWrite>,
    _guard: Option<SocketGuard>,
}
impl fmt::Debug for Stream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CancellableTlsStream")
    }
}
impl Read for Stream {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(b)
    }
}
impl Write for Stream {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.inner.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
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
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Interrupted, e))?;
        let guard = io
            .socket()
            .map(|s| self.token.socket_guard(s))
            .transpose()?;
        let stream = self.inner.connect(name, io)?;
        Ok(Box::new(Stream {
            inner: stream,
            _guard: guard,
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
