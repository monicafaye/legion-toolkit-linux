use crate::error::{LegionError, Result};
use crate::model::{IpcRequest, IpcResponse};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SYSTEM_SOCKET_PATH: &str = "/run/legion-toolkit/legiond.sock";
pub const MAX_IPC_REQUEST_BYTES: usize = 64 * 1024;
pub const MAX_IPC_RESPONSE_BYTES: usize = 1024 * 1024;

pub fn default_socket_path() -> PathBuf {
    if let Ok(path) = std::env::var("LEGIOND_SOCKET") {
        return PathBuf::from(path);
    }
    if Path::new(SYSTEM_SOCKET_PATH).exists() {
        return PathBuf::from(SYSTEM_SOCKET_PATH);
    }
    if let Some(candidate) = user_socket_path()
        && candidate.exists()
    {
        return candidate;
    }
    PathBuf::from(SYSTEM_SOCKET_PATH)
}

pub fn default_bind_socket_path() -> PathBuf {
    if let Ok(path) = std::env::var("LEGIOND_SOCKET") {
        return PathBuf::from(path);
    }
    if is_root() {
        PathBuf::from(SYSTEM_SOCKET_PATH)
    } else if let Some(path) = user_socket_path() {
        path
    } else {
        let uid = effective_uid().unwrap_or(0);
        PathBuf::from(format!("/tmp/legion-toolkit-{uid}/legiond.sock"))
    }
}

fn user_socket_path() -> Option<PathBuf> {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR")
        && !runtime.is_empty()
    {
        return Some(PathBuf::from(runtime).join("legiond.sock"));
    }
    dirs::runtime_dir()
        .map(|d| d.join("legiond.sock"))
        .or_else(|| dirs::state_dir().map(|d| d.join("legion-toolkit").join("legiond.sock")))
        .or_else(|| dirs::data_local_dir().map(|d| d.join("legion-toolkit").join("legiond.sock")))
}

pub fn effective_uid() -> Option<u32> {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(2))
                .and_then(|euid| euid.parse::<u32>().ok())
        })
}

pub fn is_root() -> bool {
    effective_uid() == Some(0)
}

#[derive(Debug, Clone)]
pub struct IpcClient {
    socket_path: PathBuf,
}

impl Default for IpcClient {
    fn default() -> Self {
        Self::new(default_socket_path())
    }
}

impl IpcClient {
    pub fn new(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
        }
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    pub fn send(&self, request: &IpcRequest) -> Result<IpcResponse> {
        let mut stream = UnixStream::connect(&self.socket_path).map_err(|e| {
            LegionError::Ipc(format!(
                "could not connect to legiond at {}: {e}",
                self.socket_path.display()
            ))
        })?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

        let mut payload =
            serde_json::to_string(request).map_err(|e| LegionError::Ipc(e.to_string()))?;
        payload.push('\n');
        stream
            .write_all(payload.as_bytes())
            .map_err(|e| LegionError::Ipc(e.to_string()))?;
        stream
            .flush()
            .map_err(|e| LegionError::Ipc(e.to_string()))?;

        let mut reader = BufReader::new(stream).take((MAX_IPC_RESPONSE_BYTES + 1) as u64);
        let mut line = String::new();
        let bytes_read = reader
            .read_line(&mut line)
            .map_err(|e| LegionError::Ipc(e.to_string()))?;
        if bytes_read > MAX_IPC_RESPONSE_BYTES {
            return Err(LegionError::Ipc(
                "response from legiond exceeded size limit".into(),
            ));
        }
        if line.trim().is_empty() {
            return Err(LegionError::Ipc("empty response from legiond".into()));
        }
        serde_json::from_str(&line).map_err(|e| LegionError::Ipc(e.to_string()))
    }
}
