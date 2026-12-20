use crate::fs::Entry;
use std::{
    path::Path,
    process::{Child, Command, Stdio},
};

#[cfg(target_os = "macos")]
pub const PROGRAM: &str = "/usr/bin/open";
#[cfg(not(target_os = "macos"))]
pub const PROGRAM: &str = "xdg-open";

pub struct Opener {
    program: &'static str,
    running: Vec<(String, Child)>,
}

impl Opener {
    pub fn new(program: &'static str) -> Self {
        Self {
            program,
            running: Vec::new(),
        }
    }

    fn command(&self, path: &Path) -> Result<Command, String> {
        if !path.is_absolute() {
            return Err("Opening a file requires an absolute path".into());
        }
        let mut command = Command::new(self.program);
        command
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        Ok(command)
    }

    pub fn open(&mut self, entry: &Entry) -> Result<(), String> {
        entry
            .verify_listed_file()
            .map_err(|error| format!("Cannot open {}: {error}. Refresh with r.", entry.name))?;
        let child = self
            .command(&entry.path)?
            .spawn()
            .map_err(|error| format!("Cannot start {}: {error}", self.program))?;
        self.running.push((entry.name.clone(), child));
        Ok(())
    }

    // Some desktop launchers stay alive until the viewer closes.
    pub fn poll_error(&mut self) -> Option<String> {
        let mut error = None;
        self.running.retain_mut(|(name, child)| {
            match child.try_wait() {
                Ok(None) => return true,
                Ok(Some(status)) if status.success() => (),
                Ok(Some(status)) => {
                    error = Some(format!(
                        "Cannot open {name}: {} exited with {status}",
                        self.program
                    ));
                }
                Err(e) => error = Some(format!("Cannot check opener for {name}: {e}")),
            }
            false
        });
        error
    }
}

#[cfg(unix)]
#[test]
fn passes_one_native_file_path_to_the_system_opener() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let path = Path::new(OsStr::from_bytes(b"/tmp/-notes \xff ' $HOME ;.txt"));
    let opener = Opener::new(PROGRAM);
    let command = opener.command(path).unwrap();
    assert_eq!(command.get_program(), PROGRAM);
    assert!(command.get_args().eq([path.as_os_str()]));
    assert!(opener.command(Path::new("-option")).is_err());
}
