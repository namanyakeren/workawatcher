#[cfg(windows)]
mod platform {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, LoadIconW, RegisterClassW,
        TranslateMessage, IDI_APPLICATION, MSG, WM_APP, WM_LBUTTONDBLCLK, WNDCLASSW,
    };

    const TRAY_ID: u32 = 1;
    const TRAY_MSG: u32 = WM_APP + 1;

    pub fn start() {
        std::thread::spawn(|| unsafe { run() });
    }

    unsafe fn run() {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name: Vec<u16> = "WorkawatcherTray\0".encode_utf16().collect();
        let wndclass = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: LoadIconW(std::ptr::null_mut(), IDI_APPLICATION),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wndclass);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = TRAY_ID;
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        data.uCallbackMessage = TRAY_MSG;
        data.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        let tip: Vec<u16> = "Workawatcher Agent\0".encode_utf16().collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        Shell_NotifyIconW(NIM_ADD, &data);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == TRAY_MSG && lparam as u32 == WM_LBUTTONDBLCLK {
            open_ui();
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn open_ui() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let port = crate::config::CURRENT_UI_PORT.load(Ordering::Relaxed);
        let url = format!("http://127.0.0.1:{port}/");
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

#[cfg(windows)]
pub fn start() {
    platform::start();
}

/// Di luar Windows tidak ada tray; agent tetap jalan untuk pengujian.
#[cfg(not(windows))]
pub fn start() {}
