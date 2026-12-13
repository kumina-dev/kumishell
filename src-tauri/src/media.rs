use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionMediaProperties as Props,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};

#[derive(Serialize, Clone, PartialEq, Default)]
pub struct NowPlaying {
    title: String,
    artist: String,
    playing: bool,
    art: Option<String>,
}

fn manager() -> windows::core::Result<Manager> {
    Manager::RequestAsync()?.join()
}

/// Prefer Spotify, fall back to whatever Windows considers current.
fn pick(mgr: &Manager) -> windows::core::Result<Option<Session>> {
    for s in mgr.GetSessions()? {
        if s.SourceAppUserModelId()?
            .to_string_lossy()
            .contains("Spotify")
        {
            return Ok(Some(s));
        }
    }
    Ok(mgr.GetCurrentSession().ok())
}

fn cover(props: &Props) -> Option<String> {
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as u32;
    let buffer = Buffer::Create(size).ok()?;
    let data = stream
        .ReadAsync(&buffer, size, InputStreamOptions::None)
        .ok()?
        .join()
        .ok()?;
    let mut bytes = vec![0u8; data.Length().ok()? as usize];
    DataReader::FromBuffer(&data)
        .ok()?
        .ReadBytes(&mut bytes)
        .ok()?;
    let mime = stream
        .ContentType()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let mime = if mime.is_empty() {
        "image/jpeg".to_string()
    } else {
        mime
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

fn read(mgr: &Manager, with_art: bool) -> windows::core::Result<NowPlaying> {
    let Some(s) = pick(mgr)? else {
        return Ok(NowPlaying::default());
    };
    let props = s.TryGetMediaPropertiesAsync()?.join()?;
    let status = s.GetPlaybackInfo()?.PlaybackStatus()?;
    Ok(NowPlaying {
        title: props.Title()?.to_string_lossy(),
        artist: props.Artist()?.to_string_lossy(),
        playing: status == Status::Playing,
        art: if with_art { cover(&props) } else { None },
    })
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let Ok(mgr) = manager() else { return };
        let mut last = NowPlaying::default();
        loop {
            let mut now = read(&mgr, false).unwrap_or_default();
            let same_track = now.title == last.title && now.artist == last.artist;
            // Spotify sometimes publishes the cover a moment after the title, so retry until we have one.
            now.art = if same_track && last.art.is_some() {
                last.art.clone()
            } else if now.title.is_empty() {
                None
            } else {
                read(&mgr, true).ok().and_then(|n| n.art)
            };
            if now != last {
                let _ = app.emit("now-playing", &now);
                last = now;
            }
            thread::sleep(Duration::from_millis(700));
        }
    });
}

#[tauri::command]
pub async fn now_playing() -> NowPlaying {
    manager().and_then(|m| read(&m, true)).unwrap_or_default()
}

#[tauri::command]
pub async fn media_action(action: String) -> Result<(), String> {
    let run = || -> windows::core::Result<()> {
        let mgr = manager()?;
        if let Some(s) = pick(&mgr)? {
            match action.as_str() {
                "toggle" => {
                    s.TryTogglePlayPauseAsync()?.join()?;
                }
                "next" => {
                    s.TrySkipNextAsync()?.join()?;
                }
                "prev" => {
                    s.TrySkipPreviousAsync()?.join()?;
                }
                _ => {}
            }
        }
        Ok(())
    };
    run().map_err(|e| e.to_string())
}
