use serde::de::DeserializeOwned;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

const USER_AGENT: &str = "DropFlow/0.1 (local-first desktop app)";

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
}

pub fn fetch_json<T: DeserializeOwned>(url: &str) -> Result<T, String> {
    let response = agent().get(url).call().map_err(|e| format!("request failed: {e}"))?;
    response.into_json::<T>().map_err(|e| format!("invalid JSON response: {e}"))
}

pub fn download_to_file<F>(url: &str, dest: &Path, mut on_progress: F) -> Result<u64, String>
where
    F: FnMut(u64, Option<u64>),
{
    let response = agent().get(url).call().map_err(|e| format!("download failed: {e}"))?;
    let total = response.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
    let mut reader = response.into_reader();
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create download dir: {e}"))?;
    }
    let mut file = File::create(dest).map_err(|e| format!("create download file: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut written: u64 = 0;
    let mut last_report = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download read error: {e}"))?;
        if n == 0 { break; }
        file.write_all(&buf[..n]).map_err(|e| format!("download write error: {e}"))?;
        written += n as u64;
        if written.saturating_sub(last_report) >= 256 * 1024 {
            last_report = written;
            on_progress(written, total);
        }
    }
    file.flush().map_err(|e| format!("download flush: {e}"))?;
    on_progress(written, total.or(Some(written)));
    Ok(written)
}

pub fn available_space_bytes(path: &Path) -> Result<u64, String> {
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        if !probe.pop() { break; }
    }
    if probe.as_os_str().is_empty() { probe = std::env::temp_dir(); }
    fs2::available_space(&probe).map_err(|e| format!("check free disk space: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn available_space_is_nonzero_on_temp_dir() {
        let free = available_space_bytes(&std::env::temp_dir()).unwrap();
        assert!(free > 0);
    }
}
