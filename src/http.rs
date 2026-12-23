//! Just enough HTTP for one small page: short requests without a body, one per connection.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const MAX_HEAD: usize = 8 * 1024;
const MAX_CONNECTIONS: usize = 32;
const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub host: String,
    pub key: String,
    /// The request comes from this PC.
    pub local: bool,
}

pub struct Response {
    pub status: &'static str,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: &'static str, kind: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self { status, kind, body: body.into() }
    }
}

impl Request {
    /// The number given for `name` in the query.
    pub fn number(&self, name: &str) -> Option<u32> {
        let mut pairs = self.query.split('&').filter_map(|p| p.split_once('='));
        pairs.find(|(n, _)| *n == name)?.1.parse().ok()
    }
}

fn parse(head: &str, local: bool) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') || first.next().is_some() {
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut r = Request {
        method: method.into(),
        path: path.into(),
        query: query.into(),
        host: String::new(),
        key: String::new(),
        local,
    };
    for (name, value) in lines.filter_map(|l| l.split_once(':')) {
        if name.eq_ignore_ascii_case("host") {
            r.host = value.trim().into();
        } else if name.eq_ignore_ascii_case("authorization") {
            r.key = value.trim().strip_prefix("Bearer ").unwrap_or_default().into();
        }
    }
    Some(r)
}

fn read_head(s: &mut TcpStream) -> Option<String> {
    let end = Instant::now() + TIMEOUT;
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    loop {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        s.set_read_timeout(Some(left)).ok()?;
        let n = s.read(&mut buf).ok().filter(|n| *n > 0)?;
        head.extend_from_slice(&buf[..n]);
        if let Some(at) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            head.truncate(at);
            return String::from_utf8(head).ok();
        }
        if head.len() > MAX_HEAD {
            return None;
        }
    }
}

/// Home and office networks, this PC, and private overlay networks such as Tailscale.
fn private(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
}

fn handle(mut s: TcpStream, answer: &impl Fn(&Request) -> Response) {
    let Ok(IpAddr::V4(from)) = s.peer_addr().map(|a| a.ip()) else { return };
    if !private(from) {
        return;
    }
    let _ = s.set_write_timeout(Some(TIMEOUT));
    let Some(head) = read_head(&mut s) else { return };
    let r = match parse(&head, from.is_loopback()) {
        Some(req) => answer(&req),
        None => Response::new("400 Bad Request", "text/plain", "Bad request"),
    };
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
         connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\r\n",
        r.status,
        r.kind,
        r.body.len()
    );
    let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&r.body));
}

pub fn serve(listener: &TcpListener, answer: impl Fn(&Request) -> Response + Send + Sync + 'static) {
    /// Gives the place back however the connection ends.
    struct Place(Arc<AtomicUsize>);
    impl Drop for Place {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }

    let answer = Arc::new(answer);
    let open = Arc::new(AtomicUsize::new(0));
    for s in listener.incoming() {
        let Ok(s) = s else {
            // A failing network stack must not turn this loop into a busy one.
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        open.fetch_add(1, Ordering::Relaxed);
        let place = Place(open.clone());
        if open.load(Ordering::Relaxed) > MAX_CONNECTIONS {
            continue;
        }
        let answer = answer.clone();
        let _ = std::thread::Builder::new().stack_size(256 * 1024).spawn(move || {
            let _place = place;
            handle(s, &*answer);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read() {
        let r = parse("POST /api/volume?to=40&x=1 HTTP/1.1\r\nhost: pc:4770\r\nAuthorization: Bearer abc", true).unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.host.as_str(), r.key.as_str()), ("POST", "/api/volume", "pc:4770", "abc"));
        assert_eq!(r.number("to"), Some(40));
        assert_eq!(r.number("no"), None);
        assert!(r.local);
    }

    #[test]
    fn nonsense_is_refused() {
        for head in ["", "GET", "GET / FTP/1", "GET http://x/ HTTP/1.1", "GET / HTTP/1.1 more"] {
            assert!(parse(head, false).is_none(), "{head}");
        }
        let r = parse("POST /api/volume?to=-4 HTTP/1.1\r\nAuthorization: abc", false).unwrap();
        assert_eq!(r.number("to"), None);
        assert_eq!(r.key, "");
    }

    #[test]
    fn only_private_networks_are_answered() {
        for ip in [[192, 168, 1, 2], [10, 0, 0, 1], [172, 16, 0, 1], [127, 0, 0, 1], [169, 254, 1, 1], [100, 64, 0, 1]] {
            assert!(private(ip.into()), "{ip:?}");
        }
        for ip in [[8, 8, 8, 8], [172, 32, 0, 1], [100, 128, 0, 1], [192, 169, 0, 1]] {
            assert!(!private(ip.into()), "{ip:?}");
        }
    }
}
