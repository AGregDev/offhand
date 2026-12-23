//! What Offhand does to the PC. In a QA run nothing here touches it: actions are only written
//! to `actions.log`, and the volume is a made-up one.

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_MEDIA_NEXT_TRACK,
    VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW, SW_SHOWNORMAL};
use windows::core::{HSTRING, w};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    ShutDown,
    Restart,
    Sleep,
}

impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Power::ShutDown => "shutdown",
            Power::Restart => "restart",
            Power::Sleep => "sleep",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Power::ShutDown, Power::Restart, Power::Sleep].into_iter().find(|p| p.name() == name)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Media {
    Previous,
    Play,
    Next,
}

struct Pretend {
    log: PathBuf,
    sound: Mutex<(u32, bool)>,
}

pub struct Pc {
    pub name: String,
    pretend: Option<Pretend>,
}

impl Pc {
    /// With a folder, a QA run that writes its log there.
    pub fn new(qa: Option<PathBuf>) -> Self {
        let name = if qa.is_some() { "QA-PC".into() } else { std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into()) };
        let pretend = qa.map(|dir| {
            let _ = std::fs::create_dir_all(&dir);
            Pretend { log: dir.join("actions.log"), sound: Mutex::new((40, false)) }
        });
        Self { name, pretend }
    }

    /// Runs `act`, or in a QA run writes `what` down and says it worked.
    fn act(&self, what: &str, act: impl FnOnce() -> bool) -> bool {
        let Some(p) = &self.pretend else { return act() };
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&p.log);
        file.and_then(|mut f| writeln!(f, "{what}")).is_ok()
    }

    /// The moment to cancel an action asked for now. Sleep loses nothing, so it waits less.
    pub fn grace(&self, action: Power) -> Duration {
        Duration::from_secs(if action == Power::Sleep { 3 } else { 10 })
    }

    pub fn power(&self, action: Power) -> bool {
        self.act(&format!("power {}", action.name()), || match action {
            // Fast startup is kept, as Start does. /f because nobody is at the PC to answer
            // "this app is preventing shutdown"; the phone says unsaved work is lost.
            Power::ShutDown => shutdown_exe(&["/s", "/hybrid", "/f", "/t", "0"]),
            Power::Restart => shutdown_exe(&["/r", "/f", "/t", "0"]),
            // SAFETY: a plain call; Windows decides whether it is allowed.
            Power::Sleep => unsafe { SetSuspendState(false, false, false) },
        })
    }

    pub fn lock(&self) -> bool {
        // SAFETY: a plain call.
        self.act("lock", || unsafe { LockWorkStation() }.is_ok())
    }

    /// Presses a media key.
    pub fn media(&self, m: Media) -> bool {
        let vk = match m {
            Media::Previous => VK_MEDIA_PREV_TRACK,
            Media::Play => VK_MEDIA_PLAY_PAUSE,
            Media::Next => VK_MEDIA_NEXT_TRACK,
        };
        self.act(&format!("media {m:?}"), || {
            let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } },
            };
            let keys = [key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)];
            // SAFETY: the inputs are complete, and the size is theirs.
            let sent = unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
            sent == 2
        })
    }

    /// The level from 0 to 100 and whether it is muted; nothing when there is no sound output.
    pub fn volume(&self) -> Option<(u32, bool)> {
        if let Some(p) = &self.pretend {
            return Some(*p.sound.lock().unwrap_or_else(PoisonError::into_inner));
        }
        with_speakers(|v| {
            // SAFETY: plain getters.
            unsafe { Ok(((v.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, v.GetMute()?.as_bool())) }
        })
    }

    pub fn set_volume(&self, level: u32) -> bool {
        if let Some(p) = &self.pretend {
            p.sound.lock().unwrap_or_else(PoisonError::into_inner).0 = level;
        }
        self.act(&format!("volume {level}"), || {
            // SAFETY: a plain setter; no event context.
            with_speakers(|v| unsafe { v.SetMasterVolumeLevelScalar(level as f32 / 100.0, std::ptr::null()) }).is_some()
        })
    }

    pub fn set_mute(&self, muted: bool) -> bool {
        if let Some(p) = &self.pretend {
            p.sound.lock().unwrap_or_else(PoisonError::into_inner).1 = muted;
        }
        self.act(&format!("mute {muted}"), || {
            // SAFETY: a plain setter; no event context.
            with_speakers(|v| unsafe { v.SetMute(muted, std::ptr::null()) }).is_some()
        })
    }
}

fn shutdown_exe(args: &[&str]) -> bool {
    // The full path, so that no other shutdown.exe can be picked up.
    let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\shutdown.exe");
    Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).status().is_ok_and(|s| s.success())
}

/// Runs `f` with the volume control of the current sound output.
fn with_speakers<T>(f: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>) -> Option<T> {
    // SAFETY: COM is initialized on this thread for as long as its objects live: they are
    // dropped inside the closure, before CoUninitialize.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let result = (|| {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let volume = all.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            f(&volume)
        })();
        CoUninitialize();
        result.ok()
    }
}

/// Opens an address in the default browser.
pub fn open(url: &str) {
    // SAFETY: the strings outlive the call.
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
}

pub fn alert(message: &str) {
    // SAFETY: the strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("Offhand"), MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a sound output, which build machines do not have: `cargo test -- --ignored`.
    /// Sets the volume and mute to what they already are.
    #[test]
    #[ignore = "uses this PC's real sound output"]
    fn the_real_volume_is_read_and_set() {
        let pc = Pc::new(None);
        let (level, muted) = pc.volume().unwrap();
        assert!(level <= 100);
        assert!(pc.set_volume(level) && pc.set_mute(muted));
        assert_eq!(pc.volume(), Some((level, muted)));
    }
}
