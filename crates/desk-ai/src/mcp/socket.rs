//! A connection between two programs of the same user on the same computer: a Unix socket or a named pipe.

use crate::folder::own;
use std::io;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncRead, AsyncWrite};

pub(crate) trait Duplex: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Duplex for T {}

/// File in the data folder that says where the running app listens.
fn notice(data: &Path) -> PathBuf {
    data.join("mcp.address")
}

/// Where the app said it listens. It may have ended since.
pub(crate) fn address_in(data: &Path) -> Option<String> {
    std::fs::read_to_string(notice(data)).ok().map(|a| a.trim().to_owned()).filter(|a| !a.is_empty())
}

pub(crate) struct Listener {
    #[cfg(unix)]
    inner: tokio::net::UnixListener,
    #[cfg(windows)]
    inner: interprocess::local_socket::tokio::Listener,
    pub address: String,
}

/// The file with the address stays: between looking whether it is still ours and removing it, an app started anew may have
/// written its own there, and would then not be found. An address where nobody listens says the same as none.
#[cfg(unix)]
impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.address);
    }
}

fn refused(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, what.to_owned())
}

fn random() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn publish(data: &Path, address: &str) -> io::Result<()> {
    use std::io::Write as _;
    let mut file = tempfile::NamedTempFile::new_in(data)?;
    file.write_all(address.as_bytes())?;
    file.persist(notice(data)).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(unix)]
impl Listener {
    /// Listens in a folder only this user can enter, on a socket only this user can open.
    pub fn open(data: &Path) -> io::Result<Self> {
        use std::os::unix::fs::PermissionsExt as _;
        // The system allows about 100 bytes for the path of a socket.
        const LONGEST: usize = 100;
        std::fs::create_dir_all(data)?;
        let file = format!("{}.sock", &random()[..12]);
        let mut folder = data.join("run");
        if folder.as_os_str().len() + 1 + file.len() > LONGEST {
            folder = std::env::temp_dir().join(format!("ailsa-desk-{}", &random()[..12]));
        }
        if !own(&folder) {
            return Err(refused("the folder for the connection belongs to somebody else"));
        }
        remove_dead(&folder);
        // Between its creation and the first `listen` a socket looks like a dead one to another window that starts at the
        // same moment. It gets the name others look for when it is ready.
        let path = folder.join(&file);
        let unborn = folder.join(format!("{}.new", file.trim_end_matches(".sock")));
        let inner = tokio::net::UnixListener::bind(&unborn)?;
        std::fs::set_permissions(&unborn, std::fs::Permissions::from_mode(0o600))?;
        std::fs::rename(&unborn, &path)?;
        let address = path.to_string_lossy().into_owned();
        publish(data, &address)?;
        Ok(Self { inner, address })
    }

    pub async fn accept(&self) -> io::Result<Box<dyn Duplex>> {
        Ok(Box::new(self.inner.accept().await?.0))
    }
}

/// Sockets left behind by an app that crashed.
#[cfg(unix)]
fn remove_dead(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "sock")
            && std::os::unix::net::UnixStream::connect(&path)
                .is_err_and(|e| e.kind() == io::ErrorKind::ConnectionRefused)
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(unix)]
pub(crate) async fn connect(address: &str) -> io::Result<Box<dyn Duplex>> {
    Ok(Box::new(tokio::net::UnixStream::connect(address).await?))
}

#[cfg(windows)]
impl Listener {
    /// A pipe with a name nobody can guess, open to the owner and the system only. Without the descriptor every user of
    /// the computer could read from it.
    pub fn open(data: &Path) -> io::Result<Self> {
        use interprocess::local_socket::{GenericFilePath, ListenerOptions, ToFsName as _};
        use interprocess::os::windows::{
            local_socket::ListenerOptionsExt as _, security_descriptor::SecurityDescriptor,
        };
        std::fs::create_dir_all(data)?;
        if !own(data) {
            return Err(refused("the data folder belongs to somebody else"));
        }
        let address = format!(r"\\.\pipe\ailsa-desk-{}", random());
        let only_owner = SecurityDescriptor::deserialize(widestring::u16cstr!("D:P(A;;GA;;;OW)(A;;GA;;;SY)"))?;
        let inner = ListenerOptions::new()
            .name(address.as_str().to_fs_name::<GenericFilePath>()?)
            .security_descriptor(only_owner)
            .create_tokio()?;
        publish(data, &address)?;
        Ok(Self { inner, address })
    }

    pub async fn accept(&self) -> io::Result<Box<dyn Duplex>> {
        use interprocess::local_socket::traits::tokio::Listener as _;
        Ok(Box::new(self.inner.accept().await?))
    }
}

#[cfg(windows)]
pub(crate) async fn connect(address: &str) -> io::Result<Box<dyn Duplex>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName as _, tokio::Stream, tokio::prelude::*};
    Ok(Box::new(Stream::connect(address.to_fs_name::<GenericFilePath>()?).await?))
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Many windows that start at the same moment in the same data folder: nobody takes the socket of another for dead.
    #[test]
    fn windows_that_start_together_leave_each_other_alone() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _inside = runtime.enter();
        for _ in 0..150 {
            let data = tempfile::tempdir().unwrap();
            let together = std::sync::Barrier::new(24);
            let open: Vec<Listener> = std::thread::scope(|s| {
                let one = || {
                    let _inside = runtime.enter();
                    together.wait();
                    Listener::open(data.path()).unwrap()
                };
                let all: Vec<_> = (0..24).map(|_| s.spawn(one)).collect();
                all.into_iter().map(|t| t.join().unwrap()).collect()
            });
            for listener in &open {
                assert!(Path::new(&listener.address).exists(), "{} is gone", listener.address);
                std::os::unix::net::UnixStream::connect(&listener.address).unwrap();
            }
        }
    }

    /// Restarted quickly, the new app writes down its address while the old one is still leaving.
    #[test]
    fn an_app_that_leaves_does_not_take_the_address_of_the_next_with_it() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _inside = runtime.enter();
        let data = tempfile::tempdir().unwrap();
        for round in 0..3000 {
            let old = Listener::open(data.path()).unwrap();
            let together = std::sync::Barrier::new(2);
            let new = std::thread::scope(|s| {
                s.spawn(|| {
                    together.wait();
                    drop(old);
                });
                let _inside = runtime.enter();
                together.wait();
                Listener::open(data.path()).unwrap()
            });
            assert_eq!(address_in(data.path()).as_deref(), Some(new.address.as_str()), "round {round}");
        }
    }
}
