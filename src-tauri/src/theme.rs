use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use windows::Foundation::TypedEventHandler;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::core::Result;

/// Windows' light/dark mode and accent colours, as CSS hex strings.
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    dark: bool,
    accent: String,
    accent_light1: String,
    accent_light2: String,
    accent_dark1: String,
}

/// Kept alive for as long as the app runs, or ColorValuesChanged stops firing.
static UI: OnceLock<UISettings> = OnceLock::new();
static LAST: Mutex<Option<Theme>> = Mutex::new(None);

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B)
}

/// The app background is black in dark mode and white in light mode.
fn is_dark(background: Color) -> bool {
    (background.R as u32 + background.G as u32 + background.B as u32) < 384
}

fn read(ui: &UISettings) -> Result<Theme> {
    let color = |t| ui.GetColorValue(t);
    Ok(Theme {
        dark: is_dark(color(UIColorType::Background)?),
        accent: hex(color(UIColorType::Accent)?),
        accent_light1: hex(color(UIColorType::AccentLight1)?),
        accent_light2: hex(color(UIColorType::AccentLight2)?),
        accent_dark1: hex(color(UIColorType::AccentDark1)?),
    })
}

impl Theme {
    pub fn is_dark(&self) -> bool {
        self.dark
    }
}

pub fn current() -> Option<Theme> {
    read(UI.get()?).ok()
}

/// Follow theme and accent changes live. Windows fires the event several times per change,
/// so only real changes are passed on.
pub fn start(app: AppHandle) -> Result<()> {
    let ui = UISettings::new()?;
    ui.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
        if let Some(theme) = current() {
            let mut last = LAST.lock().unwrap();
            if last.as_ref() != Some(&theme) {
                let _ = app.emit("theme", &theme);
                *last = Some(theme);
            }
        }
        Ok(())
    }))?;
    let _ = UI.set(ui);
    *LAST.lock().unwrap() = current();
    Ok(())
}

#[tauri::command]
pub fn theme_get() -> Option<Theme> {
    current()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color {
            A: 255,
            R: r,
            G: g,
            B: b,
        }
    }

    #[test]
    fn black_background_is_dark() {
        assert!(is_dark(rgb(0, 0, 0)));
        assert!(!is_dark(rgb(255, 255, 255)));
    }

    #[test]
    fn hex_is_lowercase_rrggbb() {
        assert_eq!(hex(rgb(0, 120, 212)), "#0078d4");
    }
}
