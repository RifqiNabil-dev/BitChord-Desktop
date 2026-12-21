#![cfg(target_os = "windows")]

use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use windows::core::w;
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HDC,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList,
    THBF_DISABLED, THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateIconIndirect, DestroyIcon, GetSystemMetrics,
    IsWindowVisible, PostMessageW, RegisterWindowMessageW, HICON, ICONINFO, MSGFLT_ALLOW,
    SM_CXSMICON, WM_APP, WM_COMMAND, WM_NCDESTROY,
};

pub const BTN_FAVORITE: u32 = 0;
pub const BTN_PREVIOUS: u32 = 1;
pub const BTN_PLAY_PAUSE: u32 = 2;
pub const BTN_NEXT: u32 = 3;

const TASKBAR_SUBCLASS_ID: usize = 0xB17C_0120;
const WM_APP_TASKBAR_SYNC: u32 = WM_APP + 0x42;

/// Immutable UI state rendered by the 4 Windows Taskbar Thumbnail Toolbar buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ToolbarSnapshot {
    pub has_track: bool,
    pub is_playing: bool,
    pub is_liked: bool,
    pub lang_is_id: bool,
}

/// Owned set of 6 high-DPI 32-bit BGRA `HICON` handles freed deterministically on drop.
struct ToolbarIcons {
    heart_outline: HICON,
    heart_filled: HICON,
    prev: HICON,
    play: HICON,
    pause: HICON,
    next: HICON,
}

impl ToolbarIcons {
    fn new_for_system_dpi() -> windows::core::Result<Self> {
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
        Self::new(size)
    }

    fn new(size: usize) -> windows::core::Result<Self> {
        let white = (255u8, 255u8, 255u8);
        let accent = (250u8, 88u8, 106u8); // BitChord keyColor (#FA586A)

        let heart_outline = create_glyph_hicon(size, white, sdf_heart_outline)?;
        let heart_filled = match create_glyph_hicon(size, accent, sdf_heart_filled) {
            Ok(icon) => icon,
            Err(err) => {
                unsafe {
                    let _ = DestroyIcon(heart_outline);
                }
                return Err(err);
            }
        };
        let prev = match create_glyph_hicon(size, white, sdf_prev) {
            Ok(icon) => icon,
            Err(err) => {
                unsafe {
                    let _ = DestroyIcon(heart_outline);
                    let _ = DestroyIcon(heart_filled);
                }
                return Err(err);
            }
        };
        let play = match create_glyph_hicon(size, white, sdf_play) {
            Ok(icon) => icon,
            Err(err) => {
                unsafe {
                    let _ = DestroyIcon(heart_outline);
                    let _ = DestroyIcon(heart_filled);
                    let _ = DestroyIcon(prev);
                }
                return Err(err);
            }
        };
        let pause = match create_glyph_hicon(size, white, sdf_pause) {
            Ok(icon) => icon,
            Err(err) => {
                unsafe {
                    let _ = DestroyIcon(heart_outline);
                    let _ = DestroyIcon(heart_filled);
                    let _ = DestroyIcon(prev);
                    let _ = DestroyIcon(play);
                }
                return Err(err);
            }
        };
        let next = match create_glyph_hicon(size, white, sdf_next) {
            Ok(icon) => icon,
            Err(err) => {
                unsafe {
                    let _ = DestroyIcon(heart_outline);
                    let _ = DestroyIcon(heart_filled);
                    let _ = DestroyIcon(prev);
                    let _ = DestroyIcon(play);
                    let _ = DestroyIcon(pause);
                }
                return Err(err);
            }
        };

        Ok(Self {
            heart_outline,
            heart_filled,
            prev,
            play,
            pause,
            next,
        })
    }
}

impl Drop for ToolbarIcons {
    fn drop(&mut self) {
        for icon in [
            self.heart_outline,
            self.heart_filled,
            self.prev,
            self.play,
            self.pause,
            self.next,
        ] {
            if !icon.is_invalid() {
                unsafe {
                    let _ = DestroyIcon(icon);
                }
            }
        }
    }
}

/// Thread-safe handle to the native Windows Taskbar Thumbnail Toolbar attached to `"main"`.
/// All COM `ITaskbarList3` operations are marshaled onto the window's STA UI thread via `PostMessageW`.
pub struct TaskbarToolbar {
    hwnd_raw: isize,
    snapshot: Mutex<ToolbarSnapshot>,
}

impl TaskbarToolbar {
    /// Subclasses the `"main"` window HWND with `SetWindowSubclass`, registers `TaskbarButtonCreated`,
    /// and prepares crisp high-DPI `HICON` handles on the UI thread.
    pub fn attach(hwnd_raw: isize, app: tauri::AppHandle) -> windows::core::Result<Arc<Self>> {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let taskbar_msg = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };
        if taskbar_msg != 0 {
            let _ = unsafe { ChangeWindowMessageFilterEx(hwnd, taskbar_msg, MSGFLT_ALLOW, None) };
        }

        let icons = ToolbarIcons::new_for_system_dpi()?;
        let toolbar = Arc::new(Self {
            hwnd_raw,
            snapshot: Mutex::new(ToolbarSnapshot::default()),
        });

        let ctx = Box::new(SubclassContext {
            app,
            toolbar: Arc::clone(&toolbar),
            taskbar_msg,
            icons,
            taskbar_list: None,
            buttons_added: false,
        });
        let ctx_ptr = Box::into_raw(ctx);

        let installed = unsafe {
            SetWindowSubclass(
                hwnd,
                Some(taskbar_subclass_proc),
                TASKBAR_SUBCLASS_ID,
                ctx_ptr as usize,
            )
        };
        if !installed.as_bool() {
            // Reclaim context immediately if subclassing failed so no HICON or heap memory leaks.
            unsafe {
                drop(Box::from_raw(ctx_ptr));
            }
            return Err(windows::core::Error::from_win32());
        }

        if unsafe { IsWindowVisible(hwnd).as_bool() } {
            toolbar.request_sync();
        }

        tracing::info!("Windows Taskbar Thumbnail Toolbar subclass attached to main HWND");
        Ok(toolbar)
    }

    /// Updates the desired toolbar state and posts a UI-thread sync message only when changed.
    pub fn update(&self, next: ToolbarSnapshot) {
        let changed = {
            let mut guard = self
                .snapshot
                .lock()
                .expect("taskbar toolbar snapshot mutex poisoned");
            if *guard == next {
                false
            } else {
                *guard = next;
                true
            }
        };
        if changed {
            self.request_sync();
        }
    }

    /// Unconditionally schedules a UI-thread `ThumbBarUpdateButtons` sync (e.g. after waking from tray).
    pub fn request_sync(&self) {
        let hwnd = HWND(self.hwnd_raw as *mut c_void);
        let _ = unsafe { PostMessageW(hwnd, WM_APP_TASKBAR_SYNC, WPARAM(0), LPARAM(0)) };
    }

    fn current_snapshot(&self) -> ToolbarSnapshot {
        *self
            .snapshot
            .lock()
            .expect("taskbar toolbar snapshot mutex poisoned")
    }
}

/// UI-thread-only context owned by the `SetWindowSubclass` hook and freed on `WM_NCDESTROY`.
struct SubclassContext {
    app: tauri::AppHandle,
    toolbar: Arc<TaskbarToolbar>,
    taskbar_msg: u32,
    icons: ToolbarIcons,
    taskbar_list: Option<ITaskbarList3>,
    buttons_added: bool,
}

impl SubclassContext {
    fn apply_to_taskbar(&mut self, hwnd: HWND, force_reinit: bool) {
        if !force_reinit && unsafe { !IsWindowVisible(hwnd).as_bool() } {
            return;
        }

        if force_reinit || self.taskbar_list.is_none() {
            match unsafe { CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) } {
                Ok(list) => {
                    if let Err(err) = unsafe { list.HrInit() } {
                        tracing::debug!(%err, "ITaskbarList3::HrInit failed");
                        return;
                    }
                    self.taskbar_list = Some(list);
                    self.buttons_added = false;
                }
                Err(err) => {
                    tracing::debug!(%err, "CoCreateInstance(ITaskbarList3) failed");
                    return;
                }
            }
        }

        let Some(ref list) = self.taskbar_list else {
            return;
        };

        let snap = self.toolbar.current_snapshot();
        let buttons = build_thumb_buttons(&self.icons, snap);

        if !self.buttons_added {
            match unsafe { list.ThumbBarAddButtons(hwnd, &buttons) } {
                Ok(()) => {
                    self.buttons_added = true;
                }
                Err(add_err) => {
                    // Buttons may already be registered for this HWND; try updating in place.
                    if unsafe { list.ThumbBarUpdateButtons(hwnd, &buttons) }.is_ok() {
                        self.buttons_added = true;
                    } else {
                        tracing::debug!(%add_err, "ThumbBarAddButtons deferred until taskbar button is ready");
                    }
                }
            }
        } else if let Err(update_err) = unsafe { list.ThumbBarUpdateButtons(hwnd, &buttons) } {
            // Explorer may have rebuilt the taskbar tab after a hide/show cycle.
            if unsafe { list.ThumbBarAddButtons(hwnd, &buttons) }.is_ok() {
                self.buttons_added = true;
            } else {
                tracing::debug!(%update_err, "ThumbBarUpdateButtons failed");
            }
        }
    }
}

unsafe extern "system" fn taskbar_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uidsubclass: usize,
    dwrefdata: usize,
) -> LRESULT {
    if dwrefdata == 0 {
        return DefSubclassProc(hwnd, umsg, wparam, lparam);
    }

    if umsg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(taskbar_subclass_proc), uidsubclass);
        let ctx = Box::from_raw(dwrefdata as *mut SubclassContext);
        drop(ctx);
        return DefSubclassProc(hwnd, umsg, wparam, lparam);
    }

    let ctx = &mut *(dwrefdata as *mut SubclassContext);

    if ctx.taskbar_msg != 0 && umsg == ctx.taskbar_msg {
        ctx.apply_to_taskbar(hwnd, true);
        return DefSubclassProc(hwnd, umsg, wparam, lparam);
    }

    if umsg == WM_APP_TASKBAR_SYNC {
        ctx.apply_to_taskbar(hwnd, false);
        return LRESULT(0);
    }

    if umsg == WM_COMMAND {
        let notif = ((wparam.0 >> 16) & 0xFFFF) as u32;
        let button_id = (wparam.0 & 0xFFFF) as u32;
        if notif == THBN_CLICKED && button_id <= BTN_NEXT {
            let app = ctx.app.clone();
            tauri::async_runtime::spawn(async move {
                crate::handle_taskbar_button_click(app, button_id).await;
            });
            return LRESULT(0);
        }
    }

    DefSubclassProc(hwnd, umsg, wparam, lparam)
}

fn encode_tooltip(text: &str) -> [u16; 260] {
    let mut buf = [0u16; 260];
    for (idx, unit) in text.encode_utf16().take(259).enumerate() {
        buf[idx] = unit;
    }
    buf
}

fn build_thumb_buttons(icons: &ToolbarIcons, snap: ToolbarSnapshot) -> [THUMBBUTTON; 4] {
    let flags = if snap.has_track {
        THBF_ENABLED
    } else {
        THBF_DISABLED
    };
    let mask = THB_ICON | THB_TOOLTIP | THB_FLAGS;

    let fav_tip = if snap.lang_is_id {
        if snap.is_liked {
            "Hapus dari Musik Disukai"
        } else {
            "Tambah ke Musik Disukai"
        }
    } else if snap.is_liked {
        "Remove from Liked Music"
    } else {
        "Add to Liked Music"
    };

    let prev_tip = if snap.lang_is_id {
        "Sebelumnya"
    } else {
        "Previous"
    };

    let play_tip = if snap.lang_is_id {
        if snap.is_playing {
            "Jeda"
        } else {
            "Putar"
        }
    } else if snap.is_playing {
        "Pause"
    } else {
        "Play"
    };

    let next_tip = if snap.lang_is_id {
        "Berikutnya"
    } else {
        "Next"
    };

    [
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_FAVORITE,
            iBitmap: 0,
            hIcon: if snap.is_liked {
                icons.heart_filled
            } else {
                icons.heart_outline
            },
            szTip: encode_tooltip(fav_tip),
            dwFlags: flags,
        },
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_PREVIOUS,
            iBitmap: 0,
            hIcon: icons.prev,
            szTip: encode_tooltip(prev_tip),
            dwFlags: flags,
        },
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_PLAY_PAUSE,
            iBitmap: 0,
            hIcon: if snap.is_playing {
                icons.pause
            } else {
                icons.play
            },
            szTip: encode_tooltip(play_tip),
            dwFlags: flags,
        },
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_NEXT,
            iBitmap: 0,
            hIcon: icons.next,
            szTip: encode_tooltip(next_tip),
            dwFlags: flags,
        },
    ]
}

/* ── Programmatic 4x4 Supersampled SDF Vector HICON Renderer ──────────────── */

fn sd_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, radius: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - radius);
    let qy = (py - cy).abs() - (hy - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

fn sd_triangle(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> f32 {
    let e0x = bx - ax;
    let e0y = by - ay;
    let e1x = cx - bx;
    let e1y = cy - by;
    let e2x = ax - cx;
    let e2y = ay - cy;

    let v0x = px - ax;
    let v0y = py - ay;
    let v1x = px - bx;
    let v1y = py - by;
    let v2x = px - cx;
    let v2y = py - cy;

    let t0 = ((v0x * e0x + v0y * e0y) / (e0x * e0x + e0y * e0y)).clamp(0.0, 1.0);
    let t1 = ((v1x * e1x + v1y * e1y) / (e1x * e1x + e1y * e1y)).clamp(0.0, 1.0);
    let t2 = ((v2x * e2x + v2y * e2y) / (e2x * e2x + e2y * e2y)).clamp(0.0, 1.0);

    let pq0x = v0x - e0x * t0;
    let pq0y = v0y - e0y * t0;
    let pq1x = v1x - e1x * t1;
    let pq1y = v1y - e1y * t1;
    let pq2x = v2x - e2x * t2;
    let pq2y = v2y - e2y * t2;

    let s = (e0x * e2y - e0y * e2x).signum();
    let d0 = pq0x * pq0x + pq0y * pq0y;
    let d1 = pq1x * pq1x + pq1y * pq1y;
    let d2 = pq2x * pq2x + pq2y * pq2y;
    let c0 = s * (v0x * e0y - v0y * e0x);
    let c1 = s * (v1x * e1y - v1y * e1x);
    let c2 = s * (v2x * e2y - v2y * e2x);

    let min_d = d0.min(d1).min(d2);
    let min_c = c0.min(c1).min(c2);
    -min_d.sqrt() * min_c.signum()
}

fn sd_heart_raw(u: f32, v: f32) -> f32 {
    let scale = 0.64;
    let px = (u - 0.5).abs() / scale;
    let py = (0.84 - v) / scale;
    let d = if py + px > 1.0 {
        let dx = px - 0.25;
        let dy = py - 0.75;
        (dx * dx + dy * dy).sqrt() - std::f32::consts::FRAC_1_SQRT_2 * 0.5
    } else {
        let d1 = px * px + (py - 1.0) * (py - 1.0);
        let m = 0.5 * (px + py).max(0.0);
        let d2 = (px - m) * (px - m) + (py - m) * (py - m);
        d1.min(d2).sqrt() * (px - py).signum()
    };
    d * scale
}

fn sdf_heart_filled(u: f32, v: f32) -> f32 {
    sd_heart_raw(u, v)
}

fn sdf_heart_outline(u: f32, v: f32) -> f32 {
    sd_heart_raw(u, v).abs() - 0.048
}

fn sdf_play(u: f32, v: f32) -> f32 {
    sd_triangle(u, v, 0.29, 0.20, 0.29, 0.80, 0.80, 0.50) - 0.018
}

fn sdf_pause(u: f32, v: f32) -> f32 {
    let left = sd_box(u, v, 0.34, 0.50, 0.09, 0.29, 0.03);
    let right = sd_box(u, v, 0.66, 0.50, 0.09, 0.29, 0.03);
    left.min(right)
}

fn sdf_prev(u: f32, v: f32) -> f32 {
    let bar = sd_box(u, v, 0.245, 0.50, 0.048, 0.26, 0.02);
    let tri = sd_triangle(u, v, 0.78, 0.23, 0.78, 0.77, 0.31, 0.50) - 0.014;
    bar.min(tri)
}

fn sdf_next(u: f32, v: f32) -> f32 {
    let tri = sd_triangle(u, v, 0.22, 0.23, 0.22, 0.77, 0.69, 0.50) - 0.014;
    let bar = sd_box(u, v, 0.755, 0.50, 0.048, 0.26, 0.02);
    tri.min(bar)
}

fn create_glyph_hicon<F>(size: usize, rgb: (u8, u8, u8), sdf: F) -> windows::core::Result<HICON>
where
    F: Fn(f32, f32) -> f32,
{
    let mut bgra = vec![0u8; size * size * 4];
    let inv_size = 1.0 / size as f32;
    let halo_width = 1.15 * inv_size;
    let samples = 4usize;
    let inv_total = 1.0 / (samples * samples) as f32;

    for y in 0..size {
        for x in 0..size {
            let mut fg_hits = 0.0f32;
            let mut halo_hits = 0.0f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let u = (x as f32 + (sx as f32 + 0.5) / samples as f32) * inv_size;
                    let v = (y as f32 + (sy as f32 + 0.5) / samples as f32) * inv_size;
                    let d = sdf(u, v);
                    if d <= 0.0 {
                        fg_hits += 1.0;
                        halo_hits += 1.0;
                    } else if d <= halo_width {
                        halo_hits += 1.0 - (d / halo_width);
                    }
                }
            }

            let fg_a = (fg_hits * inv_total).clamp(0.0, 1.0);
            let halo_a = (halo_hits * inv_total * 0.42).clamp(0.0, 1.0);

            // Composite crisp foreground over subtle dark outer halo (readable on dark & light cards).
            let out_a = fg_a + halo_a * (1.0 - fg_a);
            let idx = (y * size + x) * 4;
            if out_a > 0.001 {
                let r = (rgb.0 as f32 * fg_a / out_a).round().clamp(0.0, 255.0) as u8;
                let g = (rgb.1 as f32 * fg_a / out_a).round().clamp(0.0, 255.0) as u8;
                let b = (rgb.2 as f32 * fg_a / out_a).round().clamp(0.0, 255.0) as u8;
                let a = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                bgra[idx] = b;
                bgra[idx + 1] = g;
                bgra[idx + 2] = r;
                bgra[idx + 3] = a;
            }
        }
    }

    create_bgra_hicon(size, &bgra)
}

fn create_bgra_hicon(size: usize, bgra: &[u8]) -> windows::core::Result<HICON> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // Top-down 32-bit BGRA DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let hbm_color = unsafe {
        CreateDIBSection(
            HDC::default(),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            HANDLE::default(),
            0,
        )?
    };
    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(hbm_color);
        }
        return Err(windows::core::Error::from_win32());
    }

    unsafe {
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits_ptr as *mut u8, bgra.len());
    }

    let stride = size.div_ceil(32) * 4;
    let mask_bytes = vec![0u8; stride * size];
    let hbm_mask = unsafe {
        CreateBitmap(
            size as i32,
            size as i32,
            1,
            1,
            Some(mask_bytes.as_ptr() as *const c_void),
        )
    };
    if hbm_mask.is_invalid() {
        unsafe {
            let _ = DeleteObject(hbm_color);
        }
        return Err(windows::core::Error::from_win32());
    }

    let icon_info = ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };

    let icon_res = unsafe { CreateIconIndirect(&icon_info) };
    unsafe {
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
    }
    icon_res
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tip_to_string(tip: &[u16; 260]) -> String {
        let len = tip.iter().position(|&c| c == 0).unwrap_or(tip.len());
        String::from_utf16_lossy(&tip[..len])
    }

    #[test]
    fn creates_and_destroys_all_six_high_dpi_hicons() {
        let icons = ToolbarIcons::new(24).expect("should create 24x24 HICON set");
        assert!(!icons.heart_outline.is_invalid());
        assert!(!icons.heart_filled.is_invalid());
        assert!(!icons.prev.is_invalid());
        assert!(!icons.play.is_invalid());
        assert!(!icons.pause.is_invalid());
        assert!(!icons.next.is_invalid());
        drop(icons);
    }

    #[test]
    fn encodes_tooltip_safely_with_nul_terminator() {
        let long_str = "a".repeat(400);
        let encoded = encode_tooltip(&long_str);
        assert_eq!(encoded[259], 0);
        assert_eq!(tip_to_string(&encoded).len(), 259);
    }

    #[test]
    fn builds_disabled_and_dynamic_play_pause_favorite_buttons() {
        let icons = ToolbarIcons::new(20).expect("should create 20x20 HICON set");

        let empty = build_thumb_buttons(&icons, ToolbarSnapshot::default());
        assert_eq!(empty.len(), 4);
        for (i, btn) in empty.iter().enumerate() {
            assert_eq!(btn.iId, i as u32);
            assert_eq!(btn.dwFlags, THBF_DISABLED);
        }
        assert_eq!(empty[0].hIcon, icons.heart_outline);
        assert_eq!(empty[2].hIcon, icons.play);
        assert_eq!(tip_to_string(&empty[2].szTip), "Play");

        let active_id = build_thumb_buttons(
            &icons,
            ToolbarSnapshot {
                has_track: true,
                is_playing: true,
                is_liked: true,
                lang_is_id: true,
            },
        );
        for btn in &active_id {
            assert_eq!(btn.dwFlags, THBF_ENABLED);
        }
        assert_eq!(active_id[0].hIcon, icons.heart_filled);
        assert_eq!(tip_to_string(&active_id[0].szTip), "Hapus dari Musik Disukai");
        assert_eq!(active_id[2].hIcon, icons.pause);
        assert_eq!(tip_to_string(&active_id[2].szTip), "Jeda");
    }
}
