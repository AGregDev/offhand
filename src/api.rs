//! What each address does. Everything under `/api/` needs the key; the page itself holds no
//! secret, and the pairing page is only shown on this PC.

use crate::http::{Request, Response};
use crate::pc::{Media, Pc, Power};
use crate::timer::Timer;
use crate::{key, pair};
use std::time::Duration;

/// Longest timer, in minutes.
const MAX_MINUTES: u32 = 12 * 60;

const HTML: &str = "text/html";
const JSON: &str = "application/json";

pub struct App {
    key: String,
    port: u16,
    pub pc: Pc,
    pub timer: Timer,
}

impl App {
    pub fn new(key: String, port: u16, pc: Pc) -> Self {
        Self { key, port, pc, timer: Timer::default() }
    }
}

pub fn answer(app: &App, r: &Request) -> Response {
    let file = |kind, body: &str| Response::new("200 OK", kind, body);
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") => file(HTML, include_str!("../web/index.html")),
        ("GET", "/app.css") => file("text/css", include_str!("../web/app.css")),
        ("GET", "/app.js") => file("text/javascript", include_str!("../web/app.js")),
        ("GET", "/icon.png") => Response::new("200 OK", "image/png", include_bytes!("../web/icon.png")),
        ("GET", "/hello") => file("text/plain", "offhand"),
        // The Host check stops a web site from reading the key by pointing its own name at
        // this PC (DNS rebinding).
        ("GET", "/pair") if r.local && local_host(&r.host, app.port) => file(HTML, &pair::page(&app.key, app.port, &app.pc.name)),
        (method, path) if path.starts_with("/api/") => {
            if !key::matches(&app.key, &r.key) {
                return Response::new("401 Unauthorized", JSON, r#"{"error":"key"}"#);
            }
            match (method, path) {
                ("GET", "/api/state") => {}
                ("POST", path) => {
                    if let Err(status) = act(app, path, r) {
                        return Response::new(status, JSON, r#"{"error":"request"}"#);
                    }
                }
                _ => return not_found(),
            }
            Response::new("200 OK", JSON, state(app))
        }
        _ => not_found(),
    }
}

fn not_found() -> Response {
    Response::new("404 Not Found", "text/plain", "Not found")
}

fn local_host(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn act(app: &App, path: &str, r: &Request) -> Result<(), &'static str> {
    const BAD: &str = "400 Bad Request";
    const FAILED: &str = "500 Internal Server Error";
    let done = |ok: bool| if ok { Ok(()) } else { Err(FAILED) };
    if let Some(name) = path.strip_prefix("/api/power/") {
        let action = Power::from_name(name).ok_or("404 Not Found")?;
        let minutes = r.number("in").filter(|m| *m <= MAX_MINUTES).ok_or(BAD)?;
        let delay = if minutes == 0 { app.pc.grace(action) } else { Duration::from_secs(u64::from(minutes) * 60) };
        app.timer.set(action, delay);
        return Ok(());
    }
    match path {
        "/api/cancel" => {
            app.timer.cancel();
            Ok(())
        }
        "/api/lock" => done(app.pc.lock()),
        "/api/volume" => done(app.pc.set_volume(r.number("to").filter(|v| *v <= 100).ok_or(BAD)?)),
        "/api/mute" => done(app.pc.set_mute(r.number("to").filter(|v| *v <= 1).ok_or(BAD)? == 1)),
        "/api/media/previous" => done(app.pc.media(Media::Previous)),
        "/api/media/play" => done(app.pc.media(Media::Play)),
        "/api/media/next" => done(app.pc.media(Media::Next)),
        _ => Err("404 Not Found"),
    }
}

fn state(app: &App) -> String {
    let sound = match app.pc.volume() {
        Some((level, muted)) => format!(r#"{{"level":{level},"muted":{muted}}}"#),
        None => "null".into(),
    };
    let pending = match app.timer.pending() {
        Some((action, left)) => format!(r#"{{"action":"{}","left":{left}}}"#, action.name()),
        None => "null".into(),
    };
    let failed = app.timer.failed().map_or("null".into(), |a| format!(r#""{}""#, a.name()));
    format!(r#"{{"name":"{}","sound":{sound},"pending":{pending},"failed":{failed}}}"#, json_text(&app.pc.name))
}

fn json_text(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).flat_map(|c| matches!(c, '"' | '\\').then_some('\\').into_iter().chain([c])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn app(name: &str) -> App {
        let dir = std::env::temp_dir().join(format!("offhand-api-{name}-{}", std::process::id()));
        App::new(KEY.into(), 4770, Pc::new(Some(dir)))
    }

    fn ask(app: &App, method: &str, target: &str, key: &str) -> (u16, String) {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let r = Request { method: method.into(), path: path.into(), query: query.into(), host: "192.168.1.5:4770".into(), key: key.into(), local: false };
        let a = answer(app, &r);
        (a.status[..3].parse().unwrap(), String::from_utf8_lossy(&a.body).into_owned())
    }

    #[test]
    fn nothing_happens_without_the_key() {
        let app = app("key");
        for key in ["", "0123456789abcdef0123456789abcdee", "0123"] {
            assert_eq!(ask(&app, "POST", "/api/power/shutdown?in=0", key).0, 401);
            assert_eq!(ask(&app, "GET", "/api/state", key).0, 401);
        }
        assert!(app.timer.pending().is_none());
    }

    #[test]
    fn a_get_never_acts() {
        let app = app("get");
        assert_eq!(ask(&app, "GET", "/api/power/shutdown?in=0", KEY).0, 404);
        assert!(app.timer.pending().is_none());
    }

    #[test]
    fn power_is_scheduled_and_cancelled() {
        let app = app("power");
        let (status, body) = ask(&app, "POST", "/api/power/shutdown?in=30", KEY);
        assert_eq!(status, 200);
        assert!(body.contains(r#""pending":{"action":"shutdown","left":1800}"#), "{body}");
        assert!(ask(&app, "POST", "/api/cancel", KEY).1.contains(r#""pending":null"#));
        for bad in ["/api/power/shutdown", "/api/power/shutdown?in=721", "/api/power/shutdown?in=x"] {
            assert_eq!(ask(&app, "POST", bad, KEY).0, 400, "{bad}");
        }
        assert_eq!(ask(&app, "POST", "/api/power/explode?in=0", KEY).0, 404);
        assert!(app.timer.pending().is_none());
    }

    #[test]
    fn sound_values_are_checked() {
        let app = app("sound");
        assert!(ask(&app, "POST", "/api/volume?to=55", KEY).1.contains(r#""level":55"#));
        assert!(ask(&app, "POST", "/api/mute?to=1", KEY).1.contains(r#""muted":true"#));
        assert_eq!(ask(&app, "POST", "/api/volume?to=101", KEY).0, 400);
        assert_eq!(ask(&app, "POST", "/api/mute?to=2", KEY).0, 400);
    }

    #[test]
    fn the_pairing_page_is_for_this_pc_only() {
        let app = app("pair");
        let get = |host: &str, local| {
            let r = Request { method: "GET".into(), path: "/pair".into(), query: String::new(), host: host.into(), key: String::new(), local };
            answer(&app, &r)
        };
        assert_eq!(get("127.0.0.1:4770", false).status, "404 Not Found");
        assert_eq!(get("evil.example:4770", true).status, "404 Not Found");
        assert_eq!(get("127.0.0.1:4770", true).status, "200 OK");
    }

    #[test]
    fn names_are_escaped() {
        assert_eq!(json_text("a\"b\\c\n"), "a\\\"b\\\\c");
    }
}
