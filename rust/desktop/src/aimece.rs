//! AImece (rust/aimece) comes with the app as a program of its own: it draws its window without a web view
//! and keeps working when Reminote quits.
use crate::{Result, err, turkish};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Next to this program: under its installed name, or as cargo builds it in the workspace.
fn find(dir: &Path) -> Option<PathBuf> {
    ["reminote-aimece", "aimece"]
        .map(|name| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
        .into_iter()
        .find(|path| path.is_file())
}

/// Opens it. When it is open already, the second copy brings the first one forward and ends.
pub fn open() -> Result<()> {
    let own = std::env::current_exe().map_err(err)?;
    let program = own.parent().and_then(find).ok_or(if turkish() {
        "AImece bu kurulumda yok."
    } else {
        "AImece is not part of this installation."
    })?;
    let mut child = Command::new(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(err)?;
    // Waited for, so that it does not stay behind as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::find;

    #[test]
    fn installed_name_comes_first() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            dir.path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
        };
        assert_eq!(find(dir.path()), None);
        std::fs::write(file("aimece"), "").unwrap();
        assert_eq!(find(dir.path()), Some(file("aimece")));
        std::fs::write(file("reminote-aimece"), "").unwrap();
        assert_eq!(find(dir.path()), Some(file("reminote-aimece")));
    }
}
