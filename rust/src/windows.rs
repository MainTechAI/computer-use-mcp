//! Synchronous Win32 reads. Keep mutations and UI Automation on the shared STA worker.
pub mod activity;
mod capture;
pub mod cursor;
mod overlay;
use anyhow::{Context, Result, ensure};
use serde_json::{Value as V, json};
use std::mem::size_of_val;
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    System::Threading::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

/// Has to come before the first window or coordinate of this process.
fn use_physical_pixels() -> bool {
    static DPI: OnceLock<bool> = OnceLock::new();
    *DPI.get_or_init(|| unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0
            || SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE) == 0
            || SetProcessDPIAware() != 0
    })
}

pub fn call(method: &str, p: &V) -> Option<Result<V>> {
    let dpi = use_physical_pixels();
    Some(match method {
        "getStatus" => status(dpi),
        "getCursorPosition" => cursor(),
        "getActiveWindow" => Ok(active()),
        "listWindows" => windows(),
        "hostedProcesses" => hosted_processes(p),
        "screenshot" => capture::screenshot(p),
        _ => return None,
    })
}

fn rect(r: RECT) -> V {
    json!({"x":r.left,"y":r.top,"width":r.right.saturating_sub(r.left).max(0),"height":r.bottom.saturating_sub(r.top).max(0)})
}

fn desktop() -> V {
    unsafe {
        json!({"x":GetSystemMetrics(SM_XVIRTUALSCREEN),"y":GetSystemMetrics(SM_YVIRTUALSCREEN),
        "width":GetSystemMetrics(SM_CXVIRTUALSCREEN),"height":GetSystemMetrics(SM_CYVIRTUALSCREEN)})
    }
}

fn cursor() -> Result<V> {
    let mut pt = POINT::default();
    ensure!(unsafe { GetCursorPos(&mut pt) } != 0, "Cannot read cursor");
    Ok(json!({"x":pt.x,"y":pt.y}))
}

fn process_name(pid: u32) -> String {
    let mut path = [0u16; 2048];
    let mut len = path.len() as u32;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return String::new();
        }
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return String::new();
        }
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    std::path::Path::new(&path)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn window(h: HWND, fg: HWND) -> V {
    if h.is_null() {
        return V::Null;
    }
    let mut bounds = RECT::default();
    let mut pid = 0;
    unsafe {
        let mut title = vec![0u16; (GetWindowTextLengthW(h).clamp(0, 32767) + 1) as usize];
        let count = GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32);
        let title = String::from_utf16_lossy(&title[..count as usize]);
        GetWindowThreadProcessId(h, &mut pid);
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut bounds).cast(),
            size_of_val(&bounds) as u32,
        ) != 0
        {
            GetWindowRect(h, &mut bounds);
        }
        json!({"id":(h as isize).to_string(),"pid":pid,"processName":process_name(pid),
        "title":title,"bounds":rect(bounds),"isMinimized":IsIconic(h)!=0,"isFocused":fg==h})
    }
}
fn active() -> V {
    let h = unsafe { GetForegroundWindow() };
    window(h, h)
}

struct Listing {
    fg: HWND,
    items: Vec<V>,
}
unsafe extern "system" fn collect_window(h: HWND, data: LPARAM) -> i32 {
    // EnumWindows calls synchronously with a unique borrow of the Listing.
    unsafe {
        let mut cloaked = 0u32;
        if IsWindowVisible(h) == 0
            || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            || GetWindowTextLengthW(h) <= 0
            || (DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4) == 0
                && cloaked != 0)
        {
            return 1;
        }
        let list = &mut *(data as *mut Listing);
        let w = window(h, list.fg);
        let b = &w["bounds"];
        if w["isMinimized"] == true
            || b["width"].as_i64().unwrap_or(0) > 1
            || b["height"].as_i64().unwrap_or(0) > 1
        {
            list.items.push(w);
        }
    }
    1
}
fn windows() -> Result<V> {
    let mut list = Listing {
        fg: unsafe { GetForegroundWindow() },
        items: vec![],
    };
    ensure!(
        unsafe { EnumWindows(Some(collect_window), (&raw mut list) as LPARAM) } != 0,
        "Window enumeration failed"
    );
    Ok(json!({"windows":list.items}))
}

unsafe extern "system" fn collect_owner(h: HWND, data: LPARAM) -> i32 {
    // EnumChildWindows calls synchronously with a unique borrow of the vector.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let pids = &mut *(data as *mut Vec<u32>);
        if IsWindowVisible(h) != 0 && !pids.contains(&pid) {
            pids.push(pid);
        }
    }
    1
}

/// Other processes that draw inside a window, such as WebView2 or a Store app
/// inside its frame.
fn hosted_processes(p: &V) -> Result<V> {
    let window = &p["window"];
    let root = window["id"]
        .as_str()
        .and_then(|s| s.parse::<isize>().ok())
        .context("Invalid window id")? as HWND;
    let mut pids: Vec<u32> = vec![];
    unsafe { EnumChildWindows(root, Some(collect_owner), (&raw mut pids) as LPARAM) };
    pids.retain(|pid| window["pid"] != *pid);
    let list: Vec<V> = pids
        .into_iter()
        .map(|pid| json!({"pid":pid,"processName":process_name(pid)}))
        .collect();
    Ok(json!({"processes":list}))
}

unsafe extern "system" fn collect_display(
    h: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> i32 {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of_val(&info) as u32;
    // The first field of MONITORINFOEXW is MONITORINFO. The callback completes
    // inside EnumDisplayMonitors, while the caller owns this vector.
    unsafe {
        if GetMonitorInfoW(h, &mut info.monitorInfo) == 0 {
            return 1;
        }
        let list = &mut *(data as *mut Vec<V>);
        let (mut x, mut y) = (96, 96);
        GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        let name =
            String::from_utf16_lossy(info.szDevice.split(|c| *c == 0).next().unwrap_or_default());
        let m = info.monitorInfo;
        list.push(json!({"index":list.len(),"id":name,"name":name,"primary":m.dwFlags & MONITORINFOF_PRIMARY !=0,
            "bounds":rect(m.rcMonitor),"workArea":rect(m.rcWork),"scaleFactor":f64::from(x)/96.0}));
    }
    1
}
fn displays() -> Result<Vec<V>> {
    let mut list: Vec<V> = Vec::new();
    ensure!(
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                std::ptr::null(),
                Some(collect_display),
                (&raw mut list) as LPARAM,
            )
        } != 0
            && !list.is_empty(),
        "No desktop displays"
    );
    Ok(list)
}
fn status(dpi: bool) -> Result<V> {
    Ok(
        json!({"platform":"windows","driverName":"rust-win32-uia","dpiAware":dpi,
        "virtualBounds":desktop(),"displays":displays()?,"cursor":cursor()?,"activeWindow":active(),
        "permissions":{"screenCapture":"not_required","inputControl":"not_required","accessibility":"not_required",
        "notes":"Win32 desktop reads. Input and accessibility use the shared PowerShell worker and are subject to Windows integrity levels."}}),
    )
}
