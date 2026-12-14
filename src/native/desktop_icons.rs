//! Ask Explorer for a single visible item's icon. No desktop screenshot,
//! parsing names, file paths or cross-process memory access.
use super::*;
use windows::{
    core::{Interface, VARIANT},
    Win32::{
        System::Com::*,
        UI::Shell::{
            IFolderView2, IShellBrowser, IShellWindows, SID_STopLevelBrowser, ShellWindows,
            FOLDERVIEWMODE, SVGIO_ALLVIEW, SWC_DESKTOP, SWFO_NEEDDISPATCH,
        },
    },
};
use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_PIDL};

pub(super) const SIDE: i32 = 32;
pub(super) struct Toy {
    pub side: i32,
    pub center: (i32, i32),
    pub pixels: Vec<u8>,
}

pub(super) fn exposed((x, y): (i32, i32)) -> bool {
    if let Some(windows) = explore::mac_windows() {
        return !windows
            .iter()
            .any(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
    }
    unsafe {
        let h = WindowFromPoint(POINT { x, y });
        !h.is_null() && class(h, "SysListView32") && class(GetParent(h), "SHELLDLL_DefView")
    }
}

unsafe fn class(h: HWND, expected: &str) -> bool {
    let mut buf = [0; 64];
    let n = GetClassNameW(h, buf.as_mut_ptr(), 64);
    buf[..n as usize]
        .iter()
        .copied()
        .eq(expected.encode_utf16())
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(super) fn request(bounds: RECT, seed: u64, manual: bool) -> Option<Toy> {
    let Some(dir) = std::env::var_os("POKELIFE_DESKTOP").map(PathBuf::from) else {
        return pick(bounds, seed);
    };
    let raw = format!(
        "{seed} {} {} {} {} {}",
        manual as u8, bounds.left, bounds.right, bounds.top, bounds.bottom
    );
    let pending = dir.join("pending");
    std::fs::write(&pending, raw).ok()?;
    std::fs::rename(pending, dir.join("request")).ok()?;
    let file = dir.join(format!("reply-{seed}"));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(if manual { 18 } else { 2 }) {
        if let Ok(data) = std::fs::read(&file) {
            let _ = std::fs::remove_file(&file);
            let pos = data.iter().position(|&b| b == b'\n')?;
            let mut header = std::str::from_utf8(&data[..pos]).ok()?.split_whitespace();
            let center = (header.next()?.parse().ok()?, header.next()?.parse().ok()?);
            let side = header.next()?.parse().ok()?;
            let pixels = data[pos + 1..].to_vec();
            return (pixels.len() == 4096
                && (16..=256).contains(&side)
                && (bounds.left..bounds.right).contains(&center.0)
                && (bounds.top..bounds.bottom).contains(&center.1))
            .then_some(Toy {
                center,
                side,
                pixels,
            });
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    None
}

// Called on a worker STA. No COM pointers leave this thread.
pub(super) fn pick(bounds: RECT, seed: u64) -> Option<Toy> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let _com = Apartment;
        let windows: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
        let mut hwnd = 0;
        let dispatch = windows
            .FindWindowSW(
                &VARIANT::from(0i32),
                &VARIANT::default(),
                SWC_DESKTOP,
                &mut hwnd,
                SWFO_NEEDDISPATCH,
            )
            .ok()?;
        let provider: IServiceProvider = dispatch.cast().ok()?;
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser).ok()?;
        let view = browser.QueryActiveShellView().ok()?;
        let folder: IFolderView2 = view.cast().ok()?;
        if folder.GetCurrentFolderFlags().ok()? & windows::Win32::UI::Shell::FWF_NOICONS.0 as u32
            != 0
        {
            return None;
        }
        let list = FindWindowExW(
            view.GetWindow().ok()?.0,
            null_mut(),
            wide("SysListView32").as_ptr(),
            null(),
        );
        if list.is_null() || IsWindowVisible(list) == 0 {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if ClientToScreen(list, &mut origin) == 0 {
            return None;
        }
        let mut side = 0;
        let mut mode = FOLDERVIEWMODE::default();
        folder.GetViewModeAndIconSize(&mut mode, &mut side).ok()?;
        let count = folder.ItemCount(SVGIO_ALLVIEW).ok()?.max(0) as u64;
        for i in 0..count.min(80) {
            let Ok(pidl) = folder.Item(((seed % count + i) % count) as i32) else {
                continue;
            };
            if pidl.is_null() {
                continue;
            }
            let candidate = (|| {
                let point = folder.GetItemPosition(pidl).ok()?;
                let center = (origin.x + point.x + side / 2, origin.y + point.y + side / 2);
                if !(bounds.left..bounds.right).contains(&center.0)
                    || !(bounds.top..bounds.bottom).contains(&center.1)
                    || WindowFromPoint(POINT {
                        x: center.0,
                        y: center.1,
                    }) != list
                {
                    return None;
                }
                let mut info: SHFILEINFOW = std::mem::zeroed();
                if SHGetFileInfoW(
                    pidl.cast(),
                    0,
                    &mut info,
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_PIDL | SHGFI_ICON,
                ) == 0
                    || info.hIcon.is_null()
                {
                    return None;
                }
                let data = crate::desktop::icon_pixels(info.hIcon, SIDE);
                DestroyIcon(info.hIcon);
                let pixels = data.ok()?;
                pixels.chunks_exact(4).any(|p| p[3] > 0).then_some(Toy {
                    center,
                    pixels,
                    side: side.clamp(16, 256),
                })
            })();
            CoTaskMemFree(Some(pidl.cast()));
            if candidate.is_some() {
                return candidate;
            }
        }
        None
    }
}

#[test]
#[ignore = "interactive Windows desktop with a visible icon"]
fn pick_visible_icon() {
    let area = RECT {
        left: -32000,
        top: -32000,
        right: 32000,
        bottom: 32000,
    };
    let toy = pick(area, 0).expect("no visible desktop icon");
    assert!(exposed(toy.center));
    assert_eq!(toy.pixels.len(), (SIDE * SIDE * 4) as usize);
}
