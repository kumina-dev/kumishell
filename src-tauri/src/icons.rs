use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use windows::Win32::Foundation::{GENERIC_WRITE, SIZE};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HGDIOBJ, HPALETTE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapPaletteTypeCustom, WICBitmapUsePremultipliedAlpha,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT,
};
use windows::core::{HSTRING, Result};

const SIZE_PX: i32 = 256;

/// Something the shell can draw an icon for.
pub enum Source {
    /// An exe on disk.
    Exe(String),
    /// An installed app's AppUserModelID.
    App(String),
    /// Any image file (exe, ico, png) given as a pin's icon override.
    Image(String),
}

impl Source {
    fn parsing_name(&self) -> String {
        match self {
            Source::Exe(path) | Source::Image(path) => path.clone(),
            Source::App(id) => format!("shell:AppsFolder\\{id}"),
        }
    }

    /// Without ICONONLY packaged apps come back as a small tile logo; with it an image
    /// override would come back as the generic png/ico file icon.
    fn flags(&self) -> SIIGBF {
        match self {
            Source::Exe(_) | Source::App(_) => SIIGBF_ICONONLY,
            Source::Image(_) => SIIGBF_RESIZETOFIT,
        }
    }
}

/// Cache key for a dock item. An override gets its own key so changing it takes effect.
pub fn key(id: &str, override_path: Option<&str>) -> String {
    match override_path {
        None => id.to_string(),
        Some(path) => {
            let mut h = DefaultHasher::new();
            path.hash(&mut h);
            format!("{id}-{:016x}", h.finish())
        }
    }
}

fn cached(key: &str) -> PathBuf {
    crate::settings::dir()
        .join("icons")
        .join(format!("{key}.png"))
}

/// Keys and sources already handed to an extraction thread, so we start each one only once.
static TRIED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// The cached PNG for `key`, or None while it is being extracted or if every source failed.
pub fn get(key: &str, sources: Vec<Source>) -> Option<String> {
    let file = cached(key);
    if file.exists() {
        return Some(file.to_string_lossy().into_owned());
    }
    if sources.is_empty() {
        return None;
    }
    let attempt = format!(
        "{key}|{}",
        sources
            .iter()
            .map(Source::parsing_name)
            .collect::<Vec<_>>()
            .join("|")
    );
    if !TRIED
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(attempt)
    {
        return None;
    }
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for source in &sources {
            match extract(source, &file) {
                Ok(()) => break,
                Err(e) => eprintln!("icon for {} failed: {e}", source.parsing_name()),
            }
        }
        unsafe { CoUninitialize() };
    });
    None
}

/// Render `source` to a PNG at `out`. Writes to a temp file first so readers never see half a file.
fn extract(source: &Source, out: &Path) -> Result<()> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = out.with_extension("tmp");
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(source.parsing_name()), None)?;
        let bmp = factory.GetImage(
            SIZE {
                cx: SIZE_PX,
                cy: SIZE_PX,
            },
            source.flags(),
        )?;
        let saved = save_png(bmp, &tmp);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        saved?;
    }
    std::fs::rename(&tmp, out)?;
    Ok(())
}

/// The shell hands back a 32-bit premultiplied-alpha bitmap; WIC turns it into a straight-alpha PNG.
unsafe fn save_png(bmp: HBITMAP, out: &Path) -> Result<()> {
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap =
            wic.CreateBitmapFromHBITMAP(bmp, HPALETTE::default(), WICBitmapUsePremultipliedAlpha)?;
        let converted = wic.CreateFormatConverter()?;
        converted.Initialize(
            &bitmap,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut w, mut h) = (0, 0);
        converted.GetSize(&mut w, &mut h)?;

        let stream = wic.CreateStream()?;
        stream.InitializeFromFilename(&HSTRING::from(out.as_os_str()), GENERIC_WRITE.0)?;
        let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(windows::core::Error::empty)?;
        frame.Initialize(None)?;
        frame.SetSize(w, h)?;
        let mut format = GUID_WICPixelFormat32bppBGRA;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&converted, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_key_is_the_id() {
        assert_eq!(key("code.exe", None), "code.exe");
    }

    #[test]
    fn override_changes_the_key() {
        let a = key("code.exe", Some("C:\\a.ico"));
        let b = key("code.exe", Some("C:\\b.ico"));
        assert_ne!(a, b);
        assert!(a.starts_with("code.exe-"));
    }

    #[test]
    fn apps_go_through_apps_folder() {
        assert_eq!(
            Source::App("Microsoft.Windows.Explorer".into()).parsing_name(),
            "shell:AppsFolder\\Microsoft.Windows.Explorer"
        );
    }
}
