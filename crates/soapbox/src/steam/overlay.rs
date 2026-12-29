//! What the Steam overlay needs from the window on Linux. It hooks X11, never
//! Wayland, and takes the window's size when the window is created without
//! following later changes.

use bevy::math::UVec2;

/// If Steam started the game and X11 is there too (as XWayland), give up
/// Wayland, which the window would otherwise pick. Returns whether it did.
///
/// `SOAPBOX_WAYLAND=1` keeps Wayland and does without the overlay.
#[cfg(target_os = "linux")]
pub(super) fn prefer_x11() -> bool {
    use std::env::{var, var_os};
    // Steam preloads its overlay into games it starts. It sets the game ID
    // even with the overlay turned off, and then X11 does no harm.
    let from_steam =
        var("LD_PRELOAD").is_ok_and(|p| p.contains("gameoverlayrenderer")) || var_os("SteamGameId").is_some();
    let switch = from_steam
        && var_os("WAYLAND_DISPLAY").is_some()
        && var_os("DISPLAY").is_some()
        && !var("SOAPBOX_WAYLAND").is_ok_and(|v| v == "1");
    if switch {
        // SAFETY: `Game::build` runs this first, before Bevy starts any thread
        // that could read the environment.
        unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
    }
    switch
}

#[cfg(not(target_os = "linux"))]
pub(super) fn prefer_x11() -> bool {
    false
}

/// The primary monitor's size in pixels, on X11. Bevy creates a fullscreen
/// window at its windowed size and then enlarges it, which would leave the
/// overlay in a corner; creating it at this size avoids that.
///
/// `None` on other systems, or if the X server can't say.
pub(crate) fn fullscreen_size() -> Option<UVec2> {
    #[cfg(target_os = "linux")]
    {
        // `prefer_x11` ran already, so this is the backend the window will use.
        if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) || std::env::var_os("DISPLAY").is_none() {
            return None;
        }
        linux::primary_monitor_size()
    }
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::{CStr, c_int, c_ulong, c_void};

    use bevy::math::UVec2;

    /// Xrandr's `XRRMonitorInfo`.
    #[repr(C)]
    struct MonitorInfo {
        name: c_ulong,
        primary: c_int,
        automatic: c_int,
        noutput: c_int,
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        mwidth: c_int,
        mheight: c_int,
        outputs: *mut c_ulong,
    }

    type Display = c_void;

    /// Looks up `name` in a library opened with dlopen.
    ///
    /// # Safety
    /// `T` must be the function pointer type of that symbol.
    unsafe fn sym<T>(lib: *mut c_void, name: &CStr) -> Option<T> {
        let p = unsafe { libc::dlsym(lib, name.as_ptr()) };
        (!p.is_null()).then(|| unsafe { std::mem::transmute_copy(&p) })
    }

    pub fn primary_monitor_size() -> Option<UVec2> {
        // SAFETY: dlopen'd Xlib and Xrandr functions, each called with its
        // documented signature; the display and the monitor list are freed
        // before returning.
        unsafe {
            let x11 = libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_NOW);
            let xrandr = libc::dlopen(c"libXrandr.so.2".as_ptr(), libc::RTLD_NOW);
            if x11.is_null() || xrandr.is_null() {
                return None;
            }
            let open: unsafe extern "C" fn(*const i8) -> *mut Display = sym(x11, c"XOpenDisplay")?;
            let close: unsafe extern "C" fn(*mut Display) -> c_int = sym(x11, c"XCloseDisplay")?;
            let root: unsafe extern "C" fn(*mut Display) -> c_ulong = sym(x11, c"XDefaultRootWindow")?;
            let get_monitors: unsafe extern "C" fn(*mut Display, c_ulong, c_int, *mut c_int) -> *mut MonitorInfo =
                sym(xrandr, c"XRRGetMonitors")?;
            let free_monitors: unsafe extern "C" fn(*mut MonitorInfo) = sym(xrandr, c"XRRFreeMonitors")?;

            let display = open(std::ptr::null());
            if display.is_null() {
                return None;
            }
            let mut count = 0;
            let list = get_monitors(display, root(display), 1, &mut count);
            let size = if list.is_null() || count <= 0 {
                None
            } else {
                let monitors = std::slice::from_raw_parts(list, count as usize);
                // The primary monitor (where Bevy puts a fullscreen window),
                // else the one at the origin, else the first.
                let m = monitors
                    .iter()
                    .find(|m| m.primary != 0)
                    .or_else(|| monitors.iter().find(|m| m.x == 0 && m.y == 0))
                    .unwrap_or(&monitors[0]);
                (m.width > 0 && m.height > 0).then(|| UVec2::new(m.width as u32, m.height as u32))
            };
            if !list.is_null() {
                free_monitors(list);
            }
            close(display);
            size
        }
    }
}
