//! A shell of the phone's, kept for the browser on the mirror page: what is
//! typed goes in as it is typed, and what it writes is held until the page
//! asks for it.

use anyhow::{Context, Result};
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The shell a recovery ramdisk carries.
const SHELL: &str = "/system/bin/sh";

/// The terminal's shape, as the shell sees it: wide enough for a kernel
/// path, tall enough for a screenful.
const ROWS: u16 = 40;
const COLS: u16 = 120;

/// How long what is typed is waited on for the shell to take it.
const WRITE_WAIT: Duration = Duration::from_millis(1000);

pub struct Session {
    /// The screen's side of the terminal.
    master: File,
    child: Child,
    /// How long the shell has been gone, and nothing more is to be read.
    gone: bool,
}

impl Session {
    /// Start a shell of the phone's, in the folder it starts in.
    pub fn start() -> Result<Session> {
        let (mut master, mut slave) = (-1, -1);
        let size = libc::winsize { ws_row: ROWS, ws_col: COLS, ws_xpixel: 0, ws_ypixel: 0 };
        if unsafe { libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), &size) } != 0 {
            return Err(io::Error::last_os_error()).context("open a pseudo-terminal");
        }
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        let fd = master.as_raw_fd();
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } != 0
            || flags < 0
            || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } != 0
        {
            return Err(io::Error::last_os_error()).context("set the pseudo-terminal up");
        }
        let mut command = Command::new(SHELL);
        command
            .current_dir(Path::new("/"))
            .env("TERM", "dumb")
            .env("HOME", "/")
            // The prompt names the phone and the folder, as the terminal
            // page's shell names them: the shell's own `\h` is not one it
            // reads.
            .env("HOSTNAME", "skyward")
            .env("PS1", "${HOSTNAME}:${PWD:-?} # ")
            // The socket init made for the recovery service means nothing to
            // what the shell runs.
            .env_remove("ANDROID_SOCKET_recovery")
            .stdin(Stdio::from(slave.try_clone().context("share the terminal")?))
            .stdout(Stdio::from(slave.try_clone().context("share the terminal")?))
            .stderr(Stdio::from(slave));
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().with_context(|| format!("start {SHELL}"))?;
        Ok(Session { master: File::from(master), child, gone: false })
    }

    /// Send the shell what was typed. What the shell has not taken at once
    /// is waited on for a moment, as a terminal's own line is.
    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let mut at = 0;
        while at < bytes.len() {
            match self.master.write(&bytes[at..]) {
                Ok(n) => at += n,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let mut room = libc::pollfd { fd: self.master.as_raw_fd(), events: libc::POLLOUT, revents: 0 };
                    if unsafe { libc::poll(&mut room, 1, WRITE_WAIT.as_millis() as i32) } <= 0 {
                        anyhow::bail!("the shell took nothing typed for {WRITE_WAIT:?}");
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e).context("send the shell what was typed"),
            }
        }
        Ok(())
    }

    /// What the shell wrote, waited for up to `wait` for the first of it.
    /// Nothing comes back once the shell has ended.
    pub fn read(&mut self, wait: Duration) -> Vec<u8> {
        let mut out = Vec::new();
        let until = Instant::now() + wait;
        loop {
            let mut buf = [0u8; 16 * 1024];
            match self.master.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                // A terminal with nothing on its other side says so this way.
                Err(e) if e.raw_os_error() == Some(libc::EIO) => {
                    self.gone = true;
                    break;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    let left = until.saturating_duration_since(Instant::now());
                    if left.is_zero() || !out.is_empty() {
                        break;
                    }
                    let mut room = libc::pollfd { fd: self.master.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    if unsafe { libc::poll(&mut room, 1, left.as_millis() as i32) } <= 0 {
                        break;
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        out
    }

    /// Have the shell told the screen it is writing on was reshaped, so
    /// that what it prints for a wider screen fits the one looking at it.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Result<()> {
        let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        if unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ as _, &size) } < 0 {
            return Err(io::Error::last_os_error()).context("reshape the page's terminal");
        }
        Ok(())
    }

    /// Whether the shell has ended, and it is time for another.
    pub fn gone(&mut self) -> bool {
        if self.gone {
            return true;
        }
        matches!(self.child.try_wait(), Ok(Some(_)))
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The shell leads a session and a group of its own: signalled as a
        // group, what it started goes with it.
        unsafe {
            libc::kill(-(self.child.id() as libc::pid_t), libc::SIGHUP);
        }
        let _ = self.child.wait();
    }
}
