//! When something is copied on this computer, and whether a password manager marked it as not to be kept. Both desktop
//! apps follow the clipboard with it for their shelf.
pub use system::Watch;

#[cfg(windows)]
mod system {
    use windows_sys::{Win32::System::DataExchange::*, w};
    pub struct Watch([u32; 3]);
    impl Watch {
        pub fn new() -> Option<Self> {
            let id = |name| unsafe { RegisterClipboardFormatW(name) };
            Some(Self([
                id(w!("ExcludeClipboardContentFromMonitorProcessing")),
                id(w!("CanIncludeInClipboardHistory")),
                id(w!("Clipboard Viewer Ignore")),
            ]))
        }
        /// Goes up with every copy.
        pub fn count(&mut self) -> u64 {
            unsafe { GetClipboardSequenceNumber() as u64 }
        }
        /// Password managers mark what no history may keep.
        pub fn secret(&self) -> bool {
            self.0
                .iter()
                .any(|f| unsafe { IsClipboardFormatAvailable(*f) } != 0)
        }
    }
}
#[cfg(target_os = "macos")]
mod system {
    use objc2_app_kit::NSPasteboard;
    pub struct Watch;
    impl Watch {
        pub fn new() -> Option<Self> {
            Some(Self)
        }
        pub fn count(&mut self) -> u64 {
            NSPasteboard::generalPasteboard().changeCount() as u64
        }
        /// The marks of nspasteboard.org, which password managers use.
        pub fn secret(&self) -> bool {
            NSPasteboard::generalPasteboard().types().is_some_and(|t| {
                t.iter().any(|t| {
                    let t = t.to_string();
                    t == "org.nspasteboard.ConcealedType" || t == "org.nspasteboard.TransientType"
                })
            })
        }
    }
}
#[cfg(target_os = "linux")]
mod system {
    use x11rb::{
        connection::Connection,
        protocol::{Event, xfixes::*, xproto::ConnectionExt as _},
        rust_connection::RustConnection,
    };
    pub struct Watch(RustConnection, u64);
    impl Watch {
        pub fn new() -> Option<Self> {
            let (x, screen) = x11rb::connect(None).ok()?;
            let root = x.setup().roots[screen].root;
            let clipboard = x.intern_atom(false, b"CLIPBOARD").ok()?.reply().ok()?.atom;
            x.xfixes_query_version(5, 0).ok()?.reply().ok()?;
            x.xfixes_select_selection_input(
                root,
                clipboard,
                SelectionEventMask::SET_SELECTION_OWNER,
            )
            .ok()?
            .check()
            .ok()?;
            Some(Self(x, 0))
        }
        pub fn count(&mut self) -> u64 {
            while let Ok(Some(event)) = self.0.poll_for_event() {
                if matches!(event, Event::XfixesSelectionNotify(_)) {
                    self.1 += 1;
                }
            }
            self.1
        }
        /// X11 has no common mark for this.
        pub fn secret(&self) -> bool {
            false
        }
    }
}
