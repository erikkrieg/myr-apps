use crate::fs::Entry;
use std::{
    path::Path,
    process::{Command, Output, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

#[cfg(target_os = "macos")]
pub const PROGRAM: &str = "/usr/bin/open";
#[cfg(not(target_os = "macos"))]
pub const PROGRAM: &str = "xdg-open";

pub struct Opener {
    program: &'static str,
    errors: Sender<String>,
    replies: Receiver<String>,
}

impl Opener {
    pub fn new(program: &'static str) -> Self {
        let (errors, replies) = mpsc::channel();
        Self {
            program,
            errors,
            replies,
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
        // xdg-open can pass stderr on to a long-running, noisy viewer.
        if self.program == "/usr/bin/open" {
            command.stderr(Stdio::piped());
        }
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
        let name = entry.name.clone();
        let program = self.program;
        let errors = self.errors.clone();
        thread::spawn(move || {
            let error = match child.wait_with_output() {
                Ok(output) if output.status.success() => return,
                Ok(output) => failure(&name, program, &output),
                Err(e) => format!("Cannot check opener for {name}: {e}"),
            };
            let _ = errors.send(error);
        });
        Ok(())
    }

    pub fn poll_error(&self) -> Option<String> {
        self.replies.try_recv().ok()
    }
}

fn failure(name: &str, program: &str, output: &Output) -> String {
    let message = String::from_utf8_lossy(&output.stderr);
    if message.contains("kLSApplicationNotFoundErr") || message.contains("Code=-10814 ") {
        format!("No default app for {name}. Press e to edit.")
    } else {
        format!("Cannot open {name}: {program} ({}).", output.status)
    }
}

#[cfg(unix)]
#[test]
fn missing_association_is_distinct_from_other_open_failures() {
    use std::os::unix::process::ExitStatusExt;
    let mut output = Output {
        status: std::process::ExitStatus::from_raw(1 << 8),
        stdout: vec![],
        stderr: b"Error Domain=NSOSStatusErrorDomain Code=-10814 \"/private/path\"".to_vec(),
    };
    assert_eq!(
        failure("sample.myr", "/usr/bin/open", &output),
        "No default app for sample.myr. Press e to edit."
    );
    output.stderr.clear();
    assert_eq!(
        failure("sample.myr", "/usr/bin/open", &output),
        "Cannot open sample.myr: /usr/bin/open (exit status: 1)."
    );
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
