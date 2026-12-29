//! Reminote'un içinde çalışma. Pencere, Reminote'un ana penceresinin çocuğu olur. Yerini, boyutunu ve
//! görünürlüğünü Reminote verir (rust/desktop/src/aimece.rs).
use std::{
    cell::Cell,
    ptr::null_mut,
    sync::atomic::{AtomicIsize, Ordering},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Globalization::lstrcmpW,
        Graphics::Gdi::MapWindowPoints,
        System::Threading::{
            GetCurrentThreadId, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        },
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetFocus, SetFocus},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                CBT_CREATEWNDW, CallNextHookEx, FLASHW_TIMERNOFG, FLASHW_TRAY, FLASHWINFO,
                FlashWindowEx, GWL_EXSTYLE, GWL_STYLE, GetWindowRect, GetWindowThreadProcessId,
                HCBT_CREATEWND, HHOOK, IsChild, IsWindow, LWA_ALPHA, PostMessageW, SW_HIDE,
                SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER,
                SetLayeredWindowAttributes, SetParent, SetPropW, SetWindowLongPtrW, SetWindowPos,
                SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, WH_CBT, WINDOWPOS, WM_APP,
                WM_CLOSE, WM_CREATE, WM_DPICHANGED, WM_DPICHANGED_AFTERPARENT, WM_KILLFOCUS,
                WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_NCACTIVATE, WM_POINTERDOWN, WM_RBUTTONDOWN,
                WM_SETFOCUS, WM_SHOWWINDOW, WM_WINDOWPOSCHANGED, WM_XBUTTONDOWN, WS_CHILD,
                WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_LAYERED,
            },
        },
    },
    w,
};

/// Ardından Reminote penceresinin numarası gelir.
pub const ARGUMENT: &str = "--reminote";
/// AImece başka bir pencerede açıkken Reminote'a dönen çıkış kodu.
pub const BUSY: i32 = 3;
const ADOPT: u32 = WM_APP + 0x51;
/// Reminote öne gelince gönderir.
const RETURNED: u32 = WM_APP + 0x52;
/// Web görünümü, pencere öne gelince odağı biraz gecikmeyle kendine alır.
const SETTLING: Duration = Duration::from_millis(400);

static HOST: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static HOOK: Cell<isize> = const { Cell::new(0) };
    static ADOPTED: Cell<bool> = const { Cell::new(false) };
    /// Odak buradayken başka bir programa geçildi.
    static AWAY: Cell<bool> = const { Cell::new(false) };
    static CLAIMED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Reminote başlattıysa ana penceresini hatırlar.
pub fn requested() -> bool {
    let mut arguments = std::env::args().skip(1);
    if arguments.next().as_deref() != Some(ARGUMENT) {
        return false;
    }
    let host = arguments
        .next()
        .and_then(|number| number.parse::<isize>().ok())
        .filter(|host| unsafe { IsWindow(*host as HWND) } != 0);
    HOST.store(host.unwrap_or_default(), Ordering::Relaxed);
    host.is_some()
}

fn host() -> HWND {
    HOST.load(Ordering::Relaxed) as HWND
}

/// Bundan sonra açılan AImece penceresi daha oluşurken Reminote'a bağlanır, eframe üst pencere verdirmiyor.
pub fn catch_window() {
    let hook =
        unsafe { SetWindowsHookExW(WH_CBT, Some(created), null_mut(), GetCurrentThreadId()) };
    HOOK.set(hook as isize);
}

unsafe extern "system" fn created(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HCBT_CREATEWND as i32 {
            let name = (*(*(l as *const CBT_CREATEWNDW)).lpcs).lpszName;
            if !name.is_null() && lstrcmpW(name, w!("AImece")) == 0 {
                SetWindowSubclass(w as HWND, Some(messages), 1, 0);
                UnhookWindowsHookEx(HOOK.take() as HHOOK);
                let window = w as isize;
                std::thread::spawn(move || end_with_host(window));
                return 0;
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}

/// Reminote beklenmedik biçimde kapanırsa geride görünmeyen bir süreç kalmaz.
fn end_with_host(window: isize) {
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(host(), &mut process);
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, process);
        if process.is_null() {
            return;
        }
        WaitForSingleObject(process, INFINITE);
        CloseHandle(process);
        PostMessageW(window as HWND, WM_CLOSE, 0, 0);
    }
    std::thread::sleep(Duration::from_secs(5));
    std::process::exit(0);
}

/// Reminote'un görev çubuğundaki düğmesini yakıp söndürür. Ayrı pencerede çalışırken `false` döner.
pub fn call_attention() -> bool {
    if host().is_null() {
        return false;
    }
    let info = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd: host(),
        dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG,
        uCount: 3,
        dwTimeout: 0,
    };
    unsafe { FlashWindowEx(&info) };
    true
}

unsafe fn adopt(window: HWND) {
    unsafe {
        // Kendi katmanı olmayan çocuk pencere, web görünümünün altında kalır.
        SetWindowLongPtrW(window, GWL_EXSTYLE, WS_EX_LAYERED as isize);
        SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA);
        SetWindowLongPtrW(
            window,
            GWL_STYLE,
            (WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN) as isize,
        );
        SetParent(window, host());
    }
}

/// Çocuk pencereye WM_DPICHANGED gelmez, winit ölçeği yalnızca ondan öğrenir.
unsafe fn rescale(window: HWND) {
    unsafe {
        let dpi = GetDpiForWindow(window) as usize;
        let mut place = RECT::default();
        GetWindowRect(window, &mut place);
        MapWindowPoints(null_mut(), host(), (&raw mut place).cast::<POINT>(), 2);
        DefSubclassProc(
            window,
            WM_DPICHANGED,
            dpi | dpi << 16,
            &raw const place as LPARAM,
        );
        // winit boyutu da ölçekler. Doğrusunu Reminote verdi.
        SetWindowPos(
            window,
            null_mut(),
            place.left,
            place.top,
            place.right - place.left,
            place.bottom - place.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn claim(window: HWND) {
    CLAIMED.set(Some(Instant::now()));
    unsafe { SetFocus(window) };
}

unsafe extern "system" fn messages(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_SHOWWINDOW if w != 0 && !ADOPTED.replace(true) => {
                PostMessageW(window, ADOPT, 0, 0);
            }
            WM_CREATE => {
                let result = DefSubclassProc(window, message, w, l);
                adopt(window);
                return result;
            }
            // winit pencereyi gösterirken kendi biçimini geri yazar.
            ADOPT => {
                ShowWindow(window, SW_HIDE);
                adopt(window);
                rescale(window);
                // Reminote bunu görünce yerini verir.
                SetPropW(window, w!("Reminote"), window);
                return 0;
            }
            RETURNED => {
                if AWAY.replace(false) {
                    claim(window);
                }
                return 0;
            }
            // Çocuk pencere tıklanınca odağı kendiliğinden almaz.
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_POINTERDOWN => {
                claim(window);
            }
            // winit, etkin olduğunu yalnızca üst pencerelere gelen bu iletiden anlar.
            WM_SETFOCUS => {
                AWAY.set(false);
                DefSubclassProc(window, WM_NCACTIVATE, 1, -1);
            }
            WM_KILLFOCUS => {
                let next = w as HWND;
                AWAY.set(next.is_null());
                if CLAIMED.get().is_some_and(|at| at.elapsed() < SETTLING)
                    && IsChild(host(), next) != 0
                {
                    CLAIMED.set(None);
                    AWAY.set(true);
                    PostMessageW(window, RETURNED, 0, 0);
                }
                DefSubclassProc(window, WM_NCACTIVATE, 0, -1);
            }
            // Üstüne kilit ekranı ya da bir kutu açılınca yazılanlar Reminote'a gider.
            WM_WINDOWPOSCHANGED
                if (*(l as *const WINDOWPOS)).flags & SWP_HIDEWINDOW != 0
                    && GetFocus() == window =>
            {
                CLAIMED.set(None);
                SetFocus(host());
            }
            WM_DPICHANGED_AFTERPARENT => rescale(window),
            _ => {}
        }
        DefSubclassProc(window, message, w, l)
    }
}
