use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::thread;
use windows::{
    core::*,
    Win32::Foundation::*,
    Win32::System::LibraryLoader::GetModuleHandleW,
    Win32::UI::WindowsAndMessaging::*,
    Win32::Graphics::Gdi::*,
};

static BOSS_KEY_ACTIVE: AtomicBool = AtomicBool::new(false);
static BOSS_KEY_HWND: AtomicIsize = AtomicIsize::new(0);

// Using WDA_EXCLUDEFROMCAPTURE ensures the window is fully black on the physical monitor, 
// but entirely invisible to the Desktop Duplication API!
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x00000011;

pub fn toggle_boss_key() {
    let active = BOSS_KEY_ACTIVE.load(Ordering::Relaxed);
    if active {
        // Destroy window
        let hwnd = HWND(BOSS_KEY_HWND.load(Ordering::Relaxed) as *mut std::ffi::c_void);
        if hwnd.0 != std::ptr::null_mut() {
            unsafe {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOSS_KEY_ACTIVE.store(false, Ordering::Relaxed);
    } else {
        // Spawn window
        BOSS_KEY_ACTIVE.store(true, Ordering::Relaxed);
        thread::spawn(|| {
            unsafe {
                let instance = GetModuleHandleW(None).unwrap();
                let class_name = w!("BossKeyClass");

                let wc = WNDCLASSW {
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
                    hInstance: instance.into(),
                    lpszClassName: class_name,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wndproc),
                    hbrBackground: HBRUSH((GetStockObject(BLACK_BRUSH).0) as *mut std::ffi::c_void),
                    ..Default::default()
                };

                let atom = RegisterClassW(&wc);
                // debug_assert!(atom != 0);

                let screen_w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
                let screen_h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
                let screen_x = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let screen_y = GetSystemMetrics(SM_YVIRTUALSCREEN);

                let hwnd_result = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                    class_name,
                    w!("Boss Key"),
                    WS_POPUP | WS_VISIBLE,
                    screen_x,
                    screen_y,
                    screen_w,
                    screen_h,
                    None,
                    None,
                    instance,
                    None,
                );

                if let Ok(hwnd) = hwnd_result {
                    if hwnd.0 != std::ptr::null_mut() {
                        BOSS_KEY_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
                        // Make it fully opaque
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
                        // Hide from screen capture!
                        let _ = SetWindowDisplayAffinity(hwnd, WINDOW_DISPLAY_AFFINITY(WDA_EXCLUDEFROMCAPTURE));

                        let mut message = MSG::default();
                        while GetMessageW(&mut message, HWND::default(), 0, 0).into() {
                            let _ = TranslateMessage(&message);
                            DispatchMessageW(&message);
                        }
                        BOSS_KEY_HWND.store(0, Ordering::Relaxed);
                    }
                }
            }
        });
    }
}

extern "system" fn wndproc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}
