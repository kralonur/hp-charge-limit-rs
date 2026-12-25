use super::{Action, t};
use std::mem::size_of;
use std::path::Path;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, HANDLE, RPC_E_CHANGED_MODE, WAIT_OBJECT_0,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, w};
use windows_registry::{CURRENT_USER, Type, Value};

pub fn perform(cli: &Path, action: Action) -> Result<String, String> {
    // ShellExecute can use COM. If the worker already joined an MTA, that
    // apartment is also usable for this fixed executable verb.
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if initialized.is_err() && initialized != RPC_E_CHANGED_MODE {
        return Err(format!(
            "Could not initialize Windows authentication: {initialized:?}"
        ));
    }
    let _apartment = Apartment(initialized.is_ok());
    let file = HSTRING::from(cli.as_os_str());
    // Only known ASCII tokens, including typed numbers and mode names.
    let mut arguments = action.arguments();
    if !matches!(action, Action::Bypass(_)) {
        arguments.insert(0, "--desktop-report".into());
    }
    let parameters = HSTRING::from(arguments.join(" "));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(file.as_ptr()),
        lpParameters: windows::core::PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|error| {
        format!("Could not authorize the request (UAC may have been cancelled): {error}")
    })?;
    let process = Process(info.hProcess);
    if process.0.is_invalid() {
        return Err(
            "Windows did not return a process handle; completion could not be verified.".into(),
        );
    }
    if unsafe { WaitForSingleObject(process.0, INFINITE) } != WAIT_OBJECT_0 {
        return Err("Could not wait for the authorized CLI to finish.".into());
    }
    let mut code = 0;
    unsafe { GetExitCodeProcess(process.0, &mut code) }.map_err(|error| error.to_string())?;
    if code != 0 {
        return Err(format!(
            "Windows could not complete the request (exit {code}). See the report dialog or service logs for details."
        ));
    }
    Ok(match action {
        Action::Diagnose => "Read-only diagnostics passed. This does not prove firmware compatibility or charge blocking. Review the tested-model and manual verification instructions before installing. To copy the full report, press Ctrl+C while the report dialog is open.".into(),
        Action::Setup(_) => "Service installed and enabled at boot.".into(),
        Action::Configure(_) => "Charging settings saved.".into(),
        Action::Start => "Service start requested. Existing configuration and startup type were preserved.".into(),
        Action::Stop => "Service stopped.".into(),
        Action::Startup(_) => "Service startup updated.".into(),
        Action::Uninstall => "Service removed.".into(),
        Action::Upgrade => "Service is up to date with this desktop bundle.".into(),
        Action::ReadMode | Action::SetMode(_) | Action::Logs => "See the Windows report dialog for the result.".into(),
        Action::Bypass(_) => "Request saved. The service applies it on its next AC-powered poll.".into(),
    })
}

struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct Process(HANDLE);
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "HpChargeLimitTray";

fn tray_command(tray: &Path) -> Result<String, String> {
    let path = tray.to_str().ok_or_else(|| t!("tray.invalid_path"))?;
    Ok(format!("\"{path}\""))
}

// Both Windows installers leave another installation's Run value alone.
fn owns_autostart(value: Value, expected: &str) -> bool {
    value.ty() == Type::String
        && String::try_from(value).is_ok_and(|command| command.eq_ignore_ascii_case(expected))
}

pub fn autostart_enabled(tray: &Path) -> bool {
    let Ok(command) = tray_command(tray) else {
        return false;
    };
    CURRENT_USER
        .open(RUN_KEY)
        .and_then(|key| key.get_value(VALUE))
        .is_ok_and(|value| owns_autostart(value, &command))
}

pub fn set_autostart(tray: &Path, enabled: bool) -> Result<(), String> {
    let command = tray_command(tray)?;
    let key = CURRENT_USER.create(RUN_KEY).map_err(|e| e.to_string())?;
    match key.get_value(VALUE) {
        Ok(value) => {
            if !owns_autostart(value, &command) {
                return Err(t!("tray.autostart_conflict"));
            }
            if !enabled {
                key.remove_value(VALUE).map_err(|e| e.to_string())?;
            }
        }
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => {
            if enabled {
                key.set_string(VALUE, command).map_err(|e| e.to_string())?;
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_quoted_sibling_tray_owns_login_startup() {
        let tray = Path::new(r"C:\Program Files\HP\hp-charge-limit-tray.exe");
        let expected = tray_command(tray).unwrap();
        let same = r#""C:\Program Files\HP\HP-Charge-Limit-Tray.exe""#;
        assert!(owns_autostart(Value::from(same), &expected));
        for other in [
            r#""C:\Other\hp-charge-limit-tray.exe""#,
            r#""C:\Program Files\HP\hp-charge-limit-tray.exe" --custom"#,
            tray.to_str().unwrap(),
        ] {
            assert!(!owns_autostart(Value::from(other), &expected));
        }
        assert!(!owns_autostart(Value::from(1u32), &expected));
    }
}
