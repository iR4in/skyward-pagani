//! The phone's storage offered over FTP to a computer on the same network:
//! started as the recovery starts, and asked for the port the pages say to
//! connect to. The address is the one the WLAN joined with, which the pages
//! know already.

use skyward_net::ftp::Server;
use std::sync::OnceLock;

/// The port the server is asked for first; it takes the next free one.
const PORT: u16 = 2121;

static SERVER: OnceLock<Server> = OnceLock::new();

/// Start the server over `root`, once. Nothing is started where one already
/// runs or where the port cannot be taken.
pub fn start(root: &str) {
    if SERVER.get().is_some() {
        return;
    }
    match Server::start(root, PORT) {
        Ok(server) => {
            let _ = skyward_sys::kmsg(&format!("FTP over {root} on port {}", server.port()));
            let _ = SERVER.set(server);
        }
        Err(e) => {
            let _ = skyward_sys::kmsg(&format!("FTP over {root} did not start: {e:#}"));
        }
    }
}

/// The port the server took, once it runs.
pub fn port() -> Option<u16> {
    SERVER.get().map(Server::port)
}
