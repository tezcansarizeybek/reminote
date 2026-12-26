//! Files dropped on the island on Windows. The web view library registers for them once, when the window
//! is made, but WebView2 takes its own registration back a moment later and may take that one with it:
//! then the wheel opens and never hears of the files. What is missing is registered again here.
use std::{cell::Cell, ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, sync::mpsc};
use tauri::{AppHandle, DragDropEvent, Manager, PhysicalPosition, WebviewWindow};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, POINTL},
        Graphics::Gdi::ScreenToClient,
        System::{
            Com::{CoTaskMemFree, IDataObject},
            Ole::{
                DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
                RegisterDragDrop,
            },
            SystemServices::MODIFIERKEYS_FLAGS,
        },
        UI::{
            Shell::{IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_FILESYSPATH},
            WindowsAndMessaging::EnumChildWindows,
        },
    },
    core::{BOOL, Ref, Result, implement},
};

#[implement(IDropTarget)]
struct Target {
    app: AppHandle,
    window: HWND,
    /// Files are over the window, and not something else.
    files: Cell<bool>,
}
impl Target {
    fn at(&self, p: &POINTL) -> PhysicalPosition<f64> {
        let mut p = POINT { x: p.x, y: p.y };
        let _ = unsafe { ScreenToClient(self.window, &mut p) };
        PhysicalPosition::new(p.x.into(), p.y.into())
    }
    fn tell(&self, event: DragDropEvent) {
        super::island::dragged(&self.app, &event);
    }
    fn effect(&self) -> DROPEFFECT {
        if self.files.get() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
}
/// The dragged files. What has no path, like a picture from a page, is left out.
fn paths(data: Ref<IDataObject>) -> Vec<PathBuf> {
    let Some(data) = data.as_ref() else {
        return Vec::new();
    };
    unsafe {
        let Ok(items) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data) else {
            return Vec::new();
        };
        (0..items.GetCount().unwrap_or(0))
            .filter_map(|i| {
                let name = items
                    .GetItemAt(i)
                    .ok()?
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .ok()?;
                let path = OsString::from_wide(name.as_wide());
                CoTaskMemFree(Some(name.0 as _));
                Some(path.into())
            })
            .collect()
    }
}
#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let paths = paths(data);
        self.files.set(!paths.is_empty());
        unsafe { *effect = self.effect() };
        if self.files.get() {
            let position = self.at(at);
            self.tell(DragDropEvent::Enter { paths, position });
        }
        Ok(())
    }
    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe { *effect = self.effect() };
        if self.files.get() {
            let position = self.at(at);
            self.tell(DragDropEvent::Over { position });
        }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if self.files.replace(false) {
            self.tell(DragDropEvent::Leave);
        }
        Ok(())
    }
    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe { *effect = self.effect() };
        if self.files.replace(false) {
            let (paths, position) = (paths(data), self.at(at));
            self.tell(DragDropEvent::Drop { paths, position });
        }
        Ok(())
    }
}

/// Registers every part of the window that has no target. True when there was one.
pub fn arm(w: &WebviewWindow) -> bool {
    let (tx, rx) = mpsc::channel();
    let window = w.clone();
    // The calls come in on the thread that registers.
    let asked = w.run_on_main_thread(move || {
        let _ = tx.send(register(&window));
    });
    asked.is_ok() && rx.recv().unwrap_or(false)
}
fn register(w: &WebviewWindow) -> bool {
    unsafe extern "system" fn add(part: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(part) };
        true.into()
    }
    let Ok(window) = w.hwnd() else {
        return false;
    };
    let mut parts: Vec<HWND> = Vec::new();
    let list = LPARAM(&raw mut parts as isize);
    let _ = unsafe { EnumChildWindows(Some(window), Some(add), list) };
    let target: IDropTarget = Target {
        app: w.app_handle().clone(),
        window,
        files: Cell::new(false),
    }
    .into();
    // One that already has a target refuses a second.
    let new = parts
        .into_iter()
        .filter(|&part| unsafe { RegisterDragDrop(part, &target) }.is_ok())
        .count();
    #[cfg(debug_assertions)]
    if new > 0 {
        eprintln!("island: {new} drop targets were missing");
    }
    new > 0
}
