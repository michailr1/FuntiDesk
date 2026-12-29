//! Explicit request from the receiving computer's unlocked settings.
//! The caller cannot supply a path, executable, URL, device ID or command.
use super::{windows, win_device, HARDWARE_ID, LOCK};
use hbb_common::{bail, log, ResultType};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
    sync::Mutex,
    time::Duration,
};

const URL: &str = "https://github.com/rustdesk-org/rdev/releases/download/usbmmidd_v2/usbmmidd_v2.zip";
const SHA256: &str = "629b51e9944762bae73948171c65d09a79595cf4c771a82ebc003fbba5b24f51";
const FILES: [&str; 4] = [
    "License.txt",
    "usbmmidd.cat",
    "usbmmIdd.inf",
    "x64/usbmmIdd.dll",
];
const MAX_BYTES: u64 = 2 * 1024 * 1024;

fn extract(bytes: &[u8], dir: &Path) -> ResultType<()> {
    if hex::encode(Sha256::digest(bytes)) != SHA256 {
        bail!("Amyuni package hash mismatch");
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    fs::create_dir(dir.join("x64"))?;
    for name in FILES {
        let mut entry = zip.by_name(&format!("usbmmidd_v2/{name}"))?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))?;
        std::io::copy(&mut entry, &mut file)?;
    }
    Ok(())
}

fn ready() -> bool {
    windows::get_display_drivers()
        .iter()
        .any(|(name, code)| name == super::super::AMYUNI_IDD_DEVICE_STRING && *code == 0)
}

fn allowed() -> bool {
    cfg!(target_arch = "x86_64")
        && super::super::is_virtual_display_supported()
        && crate::platform::is_root()
        && crate::platform::is_installed()
        && crate::platform::windows::is_self_service_running()
}

pub(crate) fn install_from_service() -> &'static str {
    static BUSY: Mutex<()> = Mutex::new(());
    let Ok(_busy) = BUSY.try_lock() else {
        return "funti-monitor-busy";
    };
    if !allowed() {
        return "funti-monitor-unavailable";
    }
    if ready() {
        return "funti-monitor-ready";
    }
    if super::super::require_driver_install_permission().is_err() {
        return "funti-monitor-permission";
    }
    match install() {
        Ok(status) => status,
        Err(error) => {
            log::error!("Amyuni installation failed: {error}");
            "funti-monitor-failed"
        }
    }
}

fn install() -> ResultType<&'static str> {
    let exe = std::env::current_exe()?;
    let installed = fs::canonicalize(crate::platform::get_install_info().3)?;
    if exe.canonicalize()? != installed {
        bail!("Unexpected service executable");
    }
    let mut bytes = Vec::new();
    crate::funti_update::http()?
        .get(URL)
        .timeout(Duration::from_secs(60))
        .send()?
        .error_for_status()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    // Fresh directory next to the installed service. Never reuse a directory
    // provided by a client or a previously interrupted installation.
    let dir = exe.with_file_name(format!("amyuni-stage-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir)?;
    let result = (|| -> ResultType<&'static str> {
        extract(&bytes, &dir)?;
        // Serialize with headless/virtual display requests only after download.
        let Ok(_lock) = LOCK.lock() else {
            bail!("Monitor driver lock unavailable");
        };
        if ready() {
            return Ok("funti-monitor-ready");
        }
        if !allowed() || super::super::require_driver_install_permission().is_err() {
            return Ok("funti-monitor-permission");
        }
        let inf = dir.join("usbmmIdd.inf");
        let mut reboot = false;
        unsafe {
            win_device::install_driver(&inf.to_string_lossy(), HARDWARE_ID, &mut reboot)?;
        }
        if reboot {
            return Ok("funti-monitor-reboot");
        }
        for _ in 0..20 {
            if ready() {
                return Ok("funti-monitor-ready");
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Ok("funti-monitor-pending")
    })();
    if let Err(e) = fs::remove_dir_all(&dir) {
        log::warn!("Failed to clean up Amyuni staging: {e}");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_modified_package_before_writing() {
        let path = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        assert!(extract(b"invalid", &path).unwrap_err().to_string().contains("hash mismatch"));
        assert!(!path.exists());
    }

    #[test]
    fn package_contains_no_installer_programs() {
        assert_eq!(FILES.len(), 4);
        for name in FILES {
            assert!(matches!(name, "License.txt" | "usbmmidd.cat" | "usbmmIdd.inf" | "x64/usbmmIdd.dll"));
        }
    }
}
