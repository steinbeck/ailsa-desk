//! Large downloads.
//!
//! A download is kept in pieces ([`Parts`]) in a folder of its own. It can be interrupted at any moment, by the user, by the
//! network or by the end of the program, and [`fetch`] continues where the data end. What arrived is only used after its
//! checksum was compared with the one the app was built with, so neither the network nor a mirror has to be trusted.
//!
//! Nothing is sent but the request itself: address, position and the name and version of the app. TLS is done by rustls with
//! the certificates that the operating system trusts, so the certificates of an institute's own proxy work; the proxy is the
//! one set in the system or in the usual environment variables.

mod fetch;
mod parts;
#[cfg(feature = "test-server")]
pub mod test_server;

pub use fetch::{Patience, Trouble, fetch};
pub use parts::{Parts, Reader, Release, What};

use tokio_util::sync::CancellationToken;

/// Name under which the app introduces itself to servers. Says nothing about user or computer.
pub const USER_AGENT: &str = concat!("Ailsa-Desk/", env!("CARGO_PKG_VERSION"));

/// Stops a download from another thread. Copies belong together.
#[derive(Debug, Clone, Default)]
pub struct Stop(CancellationToken);

impl Stop {
    pub fn stop(&self) {
        self.0.cancel();
    }

    pub fn is_stopped(&self) -> bool {
        self.0.is_cancelled()
    }

    pub(crate) async fn stopped(&self) {
        self.0.cancelled().await;
    }
}

/// Bytes that can still be written to the disk on which `folder` lies.
pub fn free_space(folder: &std::path::Path) -> std::io::Result<u64> {
    // The folder may not exist yet; its nearest ancestor lies on the same disk.
    let there = folder.ancestors().find(|p| p.exists()).unwrap_or(folder);
    fs4::available_space(there)
}

/// The system reports that the disk is full or a quota is used up.
pub fn is_full(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded)
}
