//! The player's window and its volume.
use crate::media::Track;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, PWSTR, Result, w};

/// Whether `program` (chrome, youtube music...) is the one Windows calls `source` in its media controls.
fn is_player(source: &str, program: &str) -> bool {
    let source = source.to_lowercase();
    program.len() > 3 && (source.replace('-', " ").contains(&program.replace('-', " ")) || (program == "firefox" && source == "308046b0af4a39cb"))
}

/// The program of a process, in lower case and without ".exe".
fn program(process: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        read.ok()?;
        let path = String::from_utf16_lossy(&path[..length as usize]).to_lowercase();
        Some(path.rsplit('\\').next()?.trim_end_matches(".exe").to_string())
    }
}

/// The keys of a TV remote.
const TV_VOLUME_UP: usize = 24;
const TV_VOLUME_DOWN: usize = 25;
const TV_MUTE: usize = 164;

/// TVWell's own window, when it is the player: what it shows plays on the TV, so the volume and the click go there too.
fn tvwell(source: &str) -> Option<HWND> {
    if !source.to_lowercase().contains("tvwell") {
        return None;
    }
    unsafe { FindWindowW(w!("tvwell"), None).ok() }
}

/// Presses a key of the TV's remote.
fn press(tvwell: HWND, key: usize) {
    let _ = unsafe { PostMessageW(Some(tvwell), WM_APP + 3, WPARAM(key), LPARAM(0)) };
}

struct Search<'a> {
    source: &'a str,
    found: Vec<(HWND, String)>,
}

/// The player's windows with their titles, the last used first.
fn windows_of(source: &str) -> Vec<(HWND, String)> {
    unsafe extern "system" fn each(hwnd: HWND, search: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            let mut title = [0u16; 512];
            let length = GetWindowTextW(hwnd, &mut title) as usize;
            if length > 0 && IsWindowVisible(hwnd).as_bool() {
                let mut process = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut process));
                if program(process).is_some_and(|p| is_player(search.source, &p)) {
                    search.found.push((hwnd, String::from_utf16_lossy(&title[..length])));
                }
            }
            true.into()
        }
    }
    let mut search = Search { source, found: Vec::new() };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut search as isize)) };
    search.found
}

/// How well the title of a window or a tab fits the song; 0 = not at all. Spotify's web player names the song and
/// the artist, but not itself. A player's tab without the song is still better than none.
fn score(title: &str, track: &Track) -> i32 {
    let has = |text: &str| !text.is_empty() && title.contains(text);
    match has(&track.title) {
        true if has("YouTube") || has("Spotify") || has(&track.artist) => 4,
        true => 3,
        false if has("YouTube Music") => 2,
        false => has("Spotify") as i32,
    }
}

/// Brings the player to the front, a browser on the tab that plays the song. COM must be up.
pub fn open(track: &Track) {
    if let Some(tvwell) = tvwell(&track.source) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(tvwell), WM_APP + 2, WPARAM(0), LPARAM(0));
        }
        return;
    }
    let windows = windows_of(&track.source);
    let mut best = windows.first().map(|(hwnd, _)| (0, *hwnd, None));
    for (hwnd, title) in &windows {
        let shown = (score(title, track), *hwnd, None);
        let tab = best_tab(*hwnd, track).ok().flatten().map(|(score, tab)| (score, *hwnd, Some(tab)));
        for place in [Some(shown), tab].into_iter().flatten() {
            if best.as_ref().is_none_or(|b| place.0 > b.0) {
                best = Some(place);
            }
        }
    }
    let Some((_, hwnd, tab)) = best else { return };
    unsafe {
        if let Some(tab) = tab {
            let _ = tab.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).and_then(|t| t.Select());
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// The tab of a browser window that fits the song best, read from the window's accessibility tree.
#[allow(non_upper_case_globals)] // Windows' own names, in the match
fn best_tab(hwnd: HWND, track: &Track) -> Result<Option<(i32, IUIAutomationElement)>> {
    unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let walker = automation.ControlViewWalker()?;
        let mut best: Option<(i32, IUIAutomationElement)> = None;
        let mut left = vec![automation.ElementFromHandle(hwnd)?];
        let mut seen = 0;
        while let Some(element) = left.pop() {
            let mut child = walker.GetFirstChildElement(&element).ok();
            while let Some(element) = child {
                seen += 1;
                if seen > 2000 {
                    return Ok(best);
                }
                child = walker.GetNextSiblingElement(&element).ok();
                match element.CurrentControlType()? {
                    UIA_TabItemControlTypeId => {
                        let score = score(&String::from_utf16_lossy(&element.CurrentName()?), track);
                        if score > best.as_ref().map_or(0, |b| b.0) {
                            best = Some((score, element));
                        }
                    }
                    UIA_DocumentControlTypeId => {} // the page itself: large, and the tabs are not there
                    _ => left.push(element),
                }
            }
        }
        Ok(best)
    }
}

/// The player's own volume controls, not the whole system's. A program may have several. COM must be up.
fn volumes(source: &str) -> Result<Vec<ISimpleAudioVolume>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let manager: IAudioSessionManager2 = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for i in 0..sessions.GetCount()? {
            let session = sessions.GetSession(i)?;
            let process = session.cast::<IAudioSessionControl2>()?.GetProcessId().unwrap_or(0);
            if program(process).is_some_and(|p| is_player(source, &p)) {
                found.push(session.cast()?);
            }
        }
        Ok(found)
    }
}

/// Returns the new volume, 0 to 1. None when it is not known, as on a TV, which shows it itself.
pub fn change_volume(source: &str, step: f32) -> Result<Option<f32>> {
    if let Some(tvwell) = tvwell(source) {
        for _ in 0..(step.abs() * 20.0).round().min(10.0) as i32 {
            press(tvwell, if step > 0.0 { TV_VOLUME_UP } else { TV_VOLUME_DOWN });
        }
        return Ok(None);
    }
    let volumes = volumes(source)?;
    let Some(first) = volumes.first() else { return Ok(None) };
    unsafe {
        let level = (first.GetMasterVolume()? + step).clamp(0.0, 1.0);
        for volume in &volumes {
            volume.SetMasterVolume(level, std::ptr::null())?;
        }
        Ok(Some(level))
    }
}

/// Returns whether the player is silent now.
pub fn toggle_mute(source: &str) -> Result<Option<bool>> {
    if let Some(tvwell) = tvwell(source) {
        press(tvwell, TV_MUTE);
        return Ok(None);
    }
    let volumes = volumes(source)?;
    let Some(first) = volumes.first() else { return Ok(None) };
    unsafe {
        let mute = !first.GetMute()?.as_bool();
        for volume in &volumes {
            volume.SetMute(mute, std::ptr::null())?;
        }
        Ok(Some(mute))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_song_s_own_tab_wins() {
        let track = Track { title: "Song".into(), artist: "Band".into(), ..Default::default() };
        let score = |title| score(title, &track);
        assert_eq!(score("Song | YouTube Music - Playing audio"), 4);
        assert_eq!(score("Song - YouTube"), 4);
        assert_eq!(score("Song • Band"), 4);
        assert_eq!(score("Song - Search"), 3);
        assert_eq!(score("YouTube Music"), 2);
        assert_eq!(score("Spotify - Web Player"), 1);
        assert_eq!(score("Other - YouTube"), 0);
    }

    #[test]
    fn programs_match_their_media_name() {
        assert!(is_player("Chrome", "chrome"));
        assert!(is_player("MSEdge", "msedge"));
        assert!(is_player("308046B0AF4A39CB", "firefox"));
        assert!(is_player("com.github.th-ch.youtube-music", "youtube music"));
        assert!(!is_player("Chrome", "explorer"));
    }
}
