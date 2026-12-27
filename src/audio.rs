//! Muting other programs (Windows Core Audio) and playing clips (MCI).
use std::collections::BTreeSet;
use windows::core::{ComInterface, PCWSTR, PWSTR};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::GetCurrentProcessId;

unsafe fn take(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

/// Every audio session of every output device, except this program's own.
unsafe fn sessions() -> windows::core::Result<Vec<(String, ISimpleAudioVolume)>> {
    let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let own = GetCurrentProcessId();
    let mut out = Vec::new();
    for i in 0..list.GetCount()? {
        let Ok(manager) = list.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
        else { continue };
        let Ok(found) = manager.GetSessionEnumerator() else { continue };
        for j in 0..found.GetCount()? {
            let Ok(ctl) = found.GetSession(j) else { continue };
            let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
            // The system-sounds session has no single process id; mute it too.
            if ctl2.GetProcessId().map_or(false, |p| p == own) {
                continue;
            }
            let Ok(id) = ctl2.GetSessionIdentifier().map(|p| take(p)) else { continue };
            if let Ok(volume) = ctl.cast::<ISimpleAudioVolume>() {
                out.push((id, volume));
            }
        }
    }
    Ok(out)
}

/// `muted` remembers what *we* muted, so we never unmute something the user muted.
/// Returns true if the list changed (so the caller can save it).
pub unsafe fn apply_mute(want: bool, muted: &mut BTreeSet<String>) -> bool {
    if !want && muted.is_empty() {
        return false;
    }
    let Ok(all) = sessions() else { return false };
    let mut changed = false;
    let mut restored = Vec::new();
    for (id, volume) in &all {
        let is_muted = volume.GetMute().map_or(false, |b| b.as_bool());
        if want {
            if !is_muted && volume.SetMute(true, std::ptr::null()).is_ok() {
                changed |= muted.insert(id.clone());
            }
        } else if muted.contains(id) && volume.SetMute(false, std::ptr::null()).is_ok() {
            restored.push(id.clone());
        }
    }
    for id in restored {
        changed |= muted.remove(&id);
    }
    changed
}

unsafe fn mci(command: &str, reply: Option<&mut [u16]>) -> bool {
    let wide: Vec<u16> = command.encode_utf16().chain([0]).collect();
    mciSendStringW(PCWSTR(wide.as_ptr()), reply, None) == 0
}

pub unsafe fn stop() {
    mci("close clip", None);
}

pub unsafe fn play(path: &str) -> bool {
    stop();
    let kind = if path.to_ascii_lowercase().ends_with(".wav") { "waveaudio" } else { "mpegvideo" };
    let ok = mci(&format!("open \"{path}\" type {kind} alias clip"), None) && mci("play clip", None);
    if !ok {
        stop();
    }
    ok
}

pub unsafe fn is_playing() -> bool {
    let mut buf = [0u16; 32];
    mci("status clip mode", Some(&mut buf)) && String::from_utf16_lossy(&buf).starts_with("playing")
}
