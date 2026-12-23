//! Offhand: a small web server that lets a phone on the same network turn this PC off.
//!
//! `offhand.exe` starts the server if it is not running and opens the pairing page.
//! `--background` only starts the server (used at sign-in). `--qa` is a harmless test run:
//! it listens on this PC only, and logs actions instead of doing them.
#![windows_subsystem = "windows"]

mod api;
mod http;
mod key;
mod pair;
mod pc;
mod timer;

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const PORT: u16 = 4770;

struct Options {
    background: bool,
    qa: bool,
    port: u16,
}

fn options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options { background: false, qa: false, port: PORT };
    let mut args = args;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--background" => o.background = true,
            "--qa" => o.qa = true,
            "--port" => {
                let port = args.next().and_then(|p| p.parse().ok()).filter(|p| *p != 0);
                o.port = port.ok_or("--port needs a number from 1 to 65535")?;
            }
            _ => return Err(format!("Unknown option {a}. Offhand takes --background, --port <number> and --qa.")),
        }
    }
    Ok(o)
}

/// Where the key (and the log of a QA run) is kept.
fn data_dir(o: &Options) -> PathBuf {
    if o.qa {
        return std::env::temp_dir().join(format!("offhand-qa-{}", o.port));
    }
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Offhand")
}

/// Whether the program that has the port is Offhand.
fn already_running(port: u16) -> bool {
    let ask = || -> std::io::Result<String> {
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        s.write_all(b"GET /hello HTTP/1.1\r\nHost: localhost\r\n\r\n")?;
        let mut answer = String::new();
        s.take(1024).read_to_string(&mut answer)?;
        Ok(answer)
    };
    ask().is_ok_and(|a| a.ends_with("\r\n\r\noffhand"))
}

fn run() -> Result<(), String> {
    let o = options(std::env::args().skip(1))?;
    let pair_url = format!("http://127.0.0.1:{}/pair", o.port);
    let ip = if o.qa { Ipv4Addr::LOCALHOST } else { Ipv4Addr::UNSPECIFIED };
    let listener = match TcpListener::bind((ip, o.port)) {
        Ok(l) => l,
        Err(_) if already_running(o.port) => {
            if !o.background {
                pc::open(&pair_url);
            }
            return Ok(());
        }
        Err(e) => return Err(format!("Offhand cannot use port {}: {e}", o.port)),
    };

    let dir = data_dir(&o);
    let key = key::load_or_create(&dir).map_err(|e| format!("Offhand cannot save its key in {}: {e}", dir.display()))?;
    let app = Arc::new(api::App::new(key, o.port, pc::Pc::new(o.qa.then_some(dir))));
    {
        let app = app.clone();
        std::thread::spawn(move || app.timer.run(|action| app.pc.power(action)));
    }
    if !o.background && !o.qa {
        pc::open(&pair_url);
    }
    http::serve(&listener, move |req| api::answer(&app, req));
    Ok(())
}

fn main() {
    if let Err(message) = run() {
        pc::alert(&message);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        options(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn options_are_read() {
        let o = parse(&["--background", "--port", "5000"]).unwrap_or_else(|e| panic!("{e}"));
        assert!(o.background && !o.qa && o.port == 5000);
    }

    #[test]
    fn bad_options_are_refused() {
        assert!(parse(&["--port"]).is_err());
        assert!(parse(&["--port", "0"]).is_err());
        assert!(parse(&["--port", "70000"]).is_err());
        assert!(parse(&["--shutdown"]).is_err());
    }
}
