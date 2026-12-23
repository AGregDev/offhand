//! The page that pairs a phone: a QR code holding this PC's address and the key.

use qrcodegen::{QrCode, QrCodeEcc};
use std::fmt::Write;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// This PC's address on the network it uses for the internet. Nothing is sent: connecting a
/// UDP socket only makes Windows pick the route.
fn address() -> Option<Ipv4Addr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match s.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

fn svg(text: &str) -> Option<String> {
    let qr = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let mut d = String::new();
    for y in 0..qr.size() {
        for x in (0..qr.size()).filter(|x| qr.get_module(*x, y)) {
            let _ = write!(d, "M{} {}h1v1h-1z", x + 4, y + 4);
        }
    }
    let side = qr.size() + 8;
    Some(format!(r#"<svg class="qr" viewBox="0 0 {side} {side}" role="img" aria-label="Pairing code"><path d="{d}"/></svg>"#))
}

fn html_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn page(key: &str, port: u16, name: &str) -> String {
    let body = address().and_then(|ip| {
        // The key is after the #, so the phone's browser never sends it when it loads the page.
        let url = format!("http://{ip}:{port}/#{key}");
        let code = svg(&url)?;
        Some(format!(
            "{code}<p>Scan this with your phone’s camera, on the same Wi-Fi as this PC. \
             Then add the page to your home screen, or tap “Use the Android app” on it.</p>\
             <details><summary>Type the address instead</summary><p class=\"address\">{url}</p></details>\
             <p class=\"quiet\">Anyone with this code can turn {} off. Offhand keeps running when you close this page.</p>",
            html_text(name)
        ))
    });
    let body = body.unwrap_or_else(|| "<p>This PC is not on a network. Connect it, then reload this page.</p>".into());
    include_str!("../web/pair.html").replace("{{body}}", &body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_drawn_with_its_quiet_zone() {
        let s = svg("http://192.168.100.100:4770/#0123456789abcdef0123456789abcdef").unwrap();
        assert!(s.contains(r#"viewBox="0 0 41 41""#), "{}", &s[..80]);
        assert!(s.contains("M4 4h1v1h-1z"));
    }

    #[test]
    fn names_cannot_add_markup() {
        assert_eq!(html_text("<b>&"), "&lt;b&gt;&amp;");
    }
}
