//! Local Windows settings action. The elevated helper accepts no paths or URLs.
use super::{installer_handoff::directory, installer_shell, monitor_package, wide_string};
use crate::virtual_display_manager::{amyuni_idd, is_virtual_display_supported};
use hbb_common::{log, ResultType};
use std::{fs, io::Read, sync::Mutex, time::Duration};
use winapi::um::winuser::{
    MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
};

pub(crate) const ARG: &str = "--funti-install-monitor";
const URL: &str =
    "https://github.com/rustdesk-org/rdev/releases/download/usbmmidd_v2/usbmmidd_v2.zip";
const INSTALLED: u32 = 4100;
const REBOOT: u32 = 4101;
const CANCELLED: u32 = 4102;
const NETWORK: u32 = 4103;
const INVALID: u32 = 4104;
const FAILED: u32 = 4105;
static INSTALL: Mutex<()> = Mutex::new(());

fn available() -> bool {
    cfg!(target_arch = "x86_64")
        && is_virtual_display_supported()
        && super::is_cur_exe_the_installed()
        && super::is_self_service_running()
}

pub(crate) fn action(install: bool) -> &'static str {
    if !available() {
        return "unsupported";
    }
    let Ok(_lock) = INSTALL.try_lock() else {
        return "busy";
    };
    if amyuni_idd::driver_ready() {
        return "ready";
    }
    if !install {
        return "missing";
    }
    let result = std::env::current_exe()
        .map_err(hbb_common::anyhow::Error::from)
        .and_then(|exe| installer_shell::launch_elevated(&exe, ARG, true))
        .and_then(|child| child.wait());
    match result {
        Ok(INSTALLED) if amyuni_idd::driver_ready() => "ready",
        Ok(REBOOT) => "reboot",
        Ok(CANCELLED) => "cancelled",
        Ok(NETWORK) => "network",
        Ok(INVALID) => "invalid",
        Err(e) => {
            log::warn!("Virtual monitor elevation: {e}");
            "elevation"
        }
        _ => "failed",
    }
}

fn download() -> ResultType<Vec<u8>> {
    let mut bytes = Vec::new();
    crate::funti_update::http()?
        .get(URL)
        .timeout(Duration::from_secs(60))
        .send()?
        .error_for_status()?
        .take(512 * 1024)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn install(bytes: &[u8]) -> ResultType<u32> {
    let dir = directory::path()?;
    directory::create(&dir)?;
    let result = (|| -> ResultType<u32> {
        monitor_package::extract(bytes, &dir)?;
        let inf = dir.join("usbmmIdd.inf");
        let inf = inf
            .to_str()
            .ok_or_else(|| hbb_common::anyhow::anyhow!("Invalid INF path"))?;
        if amyuni_idd::driver_ready() {
            return Ok(INSTALLED);
        }
        let mut reboot = false;
        unsafe { crate::platform::win_device::install_driver(inf, "usbmmidd", &mut reboot)? };
        if reboot {
            return Ok(REBOOT);
        }
        for _ in 0..30 {
            if amyuni_idd::driver_ready() {
                return Ok(INSTALLED);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(FAILED)
    })();
    if let Err(e) = fs::remove_dir_all(&dir) {
        log::warn!("Monitor package cleanup: {e}");
    }
    result
}

pub(crate) fn run() -> u32 {
    if !available() || !matches!(super::is_elevated(None), Ok(true)) {
        return FAILED;
    }
    if amyuni_idd::driver_ready() {
        return INSTALLED;
    }
    // Require confirmation even if the command is invoked outside Flutter.
    let prompt = wide_string(&crate::lang::translate("funti-monitor-confirm".to_owned()));
    let title = wide_string("FuntiDesk · Amyuni");
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION | MB_SETFOREGROUND,
        )
    };
    if answer != IDYES {
        return CANCELLED;
    }
    let Ok(bytes) = download() else {
        return NETWORK;
    };
    if !monitor_package::verified(&bytes) {
        return INVALID;
    }
    match install(&bytes) {
        Ok(code) => code,
        Err(e) => {
            log::error!("Monitor driver setup failed: {e}");
            FAILED
        }
    }
}
