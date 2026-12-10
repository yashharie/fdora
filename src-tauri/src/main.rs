#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, Runtime};

struct ApiProcess(Mutex<Option<ManagedApi>>);

struct ManagedApi {
    child: Child,
    #[cfg(windows)]
    _job: Option<WindowsJob>,
}

#[cfg(windows)]
struct WindowsJob(isize);

#[cfg(windows)]
impl WindowsJob {
    fn attach(child: &Child) -> Option<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };

        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if configured == 0 {
                CloseHandle(job);
                return None;
            }
            let assigned = AssignProcessToJobObject(job, child.as_raw_handle() as _);
            if assigned == 0 {
                CloseHandle(job);
                return None;
            }
            Some(Self(job as isize))
        }
    }
}

#[cfg(windows)]
impl Drop for WindowsJob {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0 as _);
            }
        }
    }
}

fn startup_log_path() -> Option<PathBuf> {
    let local_app_data = env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local_app_data).join("F DORA").join("logs").join("startup.log"))
}

fn write_startup_log(message: &str) {
    let Some(path) = startup_log_path() else {
        eprintln!("F DORA startup: {message}");
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|value| value.as_secs()).unwrap_or_default();
        let _ = writeln!(file, "[unix:{timestamp}] {message}");
    } else {
        eprintln!("F DORA startup: {message}");
    }
}
#[cfg(windows)]
fn read_database_url() -> Option<String> {
    // SQLite: just return the db file path as FDORA_DB_PATH
    if let Ok(value) = env::var("FDORA_DB_PATH") {
        if !value.trim().is_empty() {
            return Some(value);
        }
    }
    // Default path
    if let Ok(appdata) = env::var("APPDATA") {
        let path = format!("{appdata}\\F DORA\\fdora.db");
        return Some(path);
    }
    None
}

#[cfg(not(windows))]
fn read_database_url() -> Option<String> {
    if let Ok(v) = env::var("FDORA_DB_PATH") { return Some(v); }
    env::var("HOME").ok().map(|h| format!("{h}/.fdora/fdora.db"))
}

#[cfg(windows)]
fn read_smtp_password() -> Option<String> {
    if let Ok(value) = env::var("FDORA_SMTP_PASSWORD") {
        if !value.trim().is_empty() {
            return Some(value);
        }
    }

    match keyring::Entry::new("F DORA", "smtp-password")
        .and_then(|entry| entry.get_password())
    {
        Ok(value) if !value.trim().is_empty() => Some(value),
        Ok(_) => None,
        Err(_) => None,
    }
}

#[cfg(not(windows))]
fn read_smtp_password() -> Option<String> {
    env::var("FDORA_SMTP_PASSWORD").ok().filter(|v| !v.trim().is_empty())
}

#[cfg(windows)]
fn read_stored_auth_token() -> Option<String> {
    match keyring::Entry::new("F DORA", "auth-token")
        .and_then(|entry| entry.get_password())
    {
        Ok(value) if !value.trim().is_empty() => Some(value),
        Ok(_) => None,
        Err(_) => None,
    }
}

#[cfg(not(windows))]
fn read_stored_auth_token() -> Option<String> {
    None
}

#[cfg(all(windows, not(debug_assertions)))]
const EMBEDDED_API_EXE: &[u8] = include_bytes!("../../services/api/target/release/fdora-api.exe");

#[cfg(all(windows, not(debug_assertions)))]
fn extract_embedded_api_executable() -> Option<PathBuf> {
    let local_app_data = env::var_os("LOCALAPPDATA")?;
    let bin_dir = PathBuf::from(local_app_data).join("F DORA").join("bin");
    if fs::create_dir_all(&bin_dir).is_err() {
        return None;
    }
    let target = bin_dir.join(format!("fdora-api-{}.exe", env!("CARGO_PKG_VERSION")));
    let needs_write = match fs::metadata(&target) {
        Ok(meta) => meta.len() != EMBEDDED_API_EXE.len() as u64,
        Err(_) => true,
    };
    if needs_write {
        let tmp = bin_dir.join(format!("fdora-api-{}.exe.tmp", std::process::id()));
        if fs::write(&tmp, EMBEDDED_API_EXE).is_err() {
            let _ = fs::remove_file(&tmp);
            return None;
        }
        if fs::rename(&tmp, &target).is_err() {
            let _ = fs::remove_file(&tmp);
            if !target.is_file() {
                return None;
            }
        }
    }
    Some(target)
}

/// Locates the bundled API executable for CLI modes that run before the
/// Tauri app (and therefore without an AppHandle): the FDORA_API_EXECUTABLE
/// override first, then the API executable installed next to this binary.
fn find_api_executable_standalone() -> Option<PathBuf> {
    if let Ok(path) = env::var("FDORA_API_EXECUTABLE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(executable) = env::current_exe() {
        if let Some(directory) = executable.parent() {
            let candidate = directory.join("fdora-api.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    #[cfg(all(windows, not(debug_assertions)))]
    if let Some(path) = extract_embedded_api_executable() {
        return Some(path);
    }
    None
}

#[cfg(windows)]
fn handle_credential_setup_command() -> bool {
    if env::args().nth(1).as_deref() != Some("--store-db-credential") {
        return false;
    }

    let mut connection_string = String::new();
    if std::io::stdin().read_to_string(&mut connection_string).is_err()
        || connection_string.trim().is_empty()
    {
        eprintln!("No database connection string was provided on standard input.");
        std::process::exit(2);
    }

    match keyring::Entry::new("F DORA", "postgresql-connection")
        .and_then(|entry| entry.set_password(connection_string.trim()))
    {
        Ok(()) => {
            println!("F DORA database credentials were saved in Windows Credential Manager.");
            true
        }
        Err(error) => {
            eprintln!("Could not save F DORA database credentials: {error}");
            std::process::exit(3);
        }
    }
}

#[cfg(not(windows))]
fn handle_credential_setup_command() -> bool {
    false
}

/// CLI mode used by the "F DORA Email Delivery" Windows scheduled task:
/// reads the database connection string and the SMTP password from Windows
/// Credential Manager, then runs one delivery pass in the bundled API
/// executable. This lets daily reports go out even while the desktop window
/// is closed.
fn handle_email_worker_command() -> bool {
    if env::args().nth(1).as_deref() != Some("--run-email-worker") {
        return false;
    }

    let Some(database_url) = read_database_url() else {
        eprintln!("F DORA: database credentials are not configured for the email delivery worker.");
        std::process::exit(2);
    };
    let Some(executable) = find_api_executable_standalone() else {
        eprintln!("F DORA: fdora-api.exe was not found for the email delivery worker.");
        std::process::exit(2);
    };

    let mut command = Command::new(executable);
    command.arg("--email-worker").env("FDORA_DB_PATH", database_url);
    if let Some(password) = read_smtp_password() {
        command.env("FDORA_SMTP_PASSWORD", password);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    match command.status() {
        Ok(status) if status.success() => true,
        Ok(status) => {
            eprintln!("F DORA: the email delivery worker exited with {status}.");
            std::process::exit(1);
        }
        Err(error) => {
            eprintln!("F DORA: could not start the email delivery worker: {error}");
            std::process::exit(1);
        }
    }
}


fn find_api_executable<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<PathBuf> {
    if let Ok(path) = env::var("FDORA_API_EXECUTABLE") {
        let path = PathBuf::from(path);
        if path.is_file() { return Some(path); }
    }

    // Check Tauri resource directory (installed/bundled path)
    if let Some(path) = app.path()
        .resource_dir()
        .ok()
        .map(|dir| dir.join("fdora-api.exe"))
        .filter(|p| p.is_file())
    {
        return Some(path);
    }

    // Fallback: look next to the desktop executable (dev builds or side-by-side portable copy)
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("fdora-api.exe");
            if candidate.is_file() { return Some(candidate); }
        }
    }

    // Fallback for standalone single-exe execution in release builds
    #[cfg(all(windows, not(debug_assertions)))]
    if let Some(path) = extract_embedded_api_executable() {
        return Some(path);
    }

    None
}

fn api_is_ready() -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], 8787));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(300)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let request = b"GET /health/ready HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    if stream.write_all(request).is_err() {
        return false;
    }

    let mut response = [0_u8; 256];
    let Ok(bytes_read) = stream.read(&mut response) else {
        return false;
    };
    let response = String::from_utf8_lossy(&response[..bytes_read]);
    response.starts_with("HTTP/1.1 200") || response.starts_with("HTTP/1.0 200")
}

fn wait_for_api(child: &mut Child) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("Could not check the API process: {error}"))?
        {
            return Err(format!("The API process exited during startup ({status}). Check its database configuration."));
        }
        if api_is_ready() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err("The API did not become ready within 20 seconds. Check %LOCALAPPDATA%\\F DORA\\logs\\startup.log for details.".to_string())
}

fn start_local_api<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Option<ManagedApi>, String> {
    let Some(database_url) = read_database_url() else {
        return Err("Database credentials are missing. Install F DORA using the installer.".to_string());
    };

    // Ensure the data directory exists before the API tries to open the SQLite file
    if let Some(parent) = std::path::Path::new(&database_url).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let Some(executable) = find_api_executable(app) else {
        return Err("fdora-api.exe is missing from the installed application resources. Repair or reinstall F DORA.".to_string());
    };

    let mut command = Command::new(executable);
    command
        .env("FDORA_DB_PATH", database_url)
        .env("FDORA_API_HOST", "127.0.0.1")
        .env("FDORA_API_PORT", "8787");
    if let Some(password) = read_smtp_password() {
        command.env("FDORA_SMTP_PASSWORD", password);
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    if let Some(path) = startup_log_path() {
        if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
        if let Ok(log) = OpenOptions::new().create(true).append(true).open(path) {
            if let Ok(stderr) = log.try_clone() {
                command.stdout(Stdio::from(log)).stderr(Stdio::from(stderr));
            }
        }
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start the F DORA API: {error}"))?;

    #[cfg(windows)]
    let job = WindowsJob::attach(&child);

    if let Err(error) = wait_for_api(&mut child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }

    Ok(Some(ManagedApi {
        child,
        #[cfg(windows)]
        _job: job,
    }))
}

#[tauri::command]
fn save_smtp_credential(password: String) -> Result<(), String> {
    if password.trim().is_empty() || password.len() > 4096 {
        return Err("Enter a valid SMTP password.".to_string());
    }
    #[cfg(windows)]
    {
        keyring::Entry::new("F DORA", "smtp-password")
            .and_then(|entry| entry.set_password(&password))
            .map_err(|_| "Windows Credential Manager could not save the SMTP password.".to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = password;
        Err("SMTP credential storage is supported only in the Windows desktop app.".to_string())
    }
}

/// Sends a short test email through the bundled API's --test-smtp mode.
/// The SMTP password never reaches the API's HTTP surface; it is passed to
/// the child process through its environment, exactly like the worker does.
#[tauri::command]
fn test_smtp_connection(app: tauri::AppHandle) -> Result<String, String> {
    let Some(database_url) = read_database_url() else {
        return Err("Database credentials are not configured for this Windows user.".into());
    };
    let Some(executable) = find_api_executable(&app).or_else(find_api_executable_standalone) else {
        return Err("The F DORA API executable was not found. Reinstall the app.".into());
    };

    let mut command = Command::new(executable);
    command
        .arg("--test-smtp")
        .env("FDORA_DB_PATH", database_url)
        .stdin(std::process::Stdio::null());
    if let Some(password) = read_smtp_password() {
        command.env("FDORA_SMTP_PASSWORD", password);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let output = command.output().map_err(|error| format!("Could not run the SMTP test: {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() {
        Ok(stdout)
    } else {
        Err(stdout)
    }
}

#[tauri::command]
fn save_auth_token(token: String) -> Result<(), String> {
    if token.trim().is_empty() || token.len() > 1024 {
        return Err("Invalid session token.".to_string());
    }
    #[cfg(windows)]
    {
        keyring::Entry::new("F DORA", "auth-token")
            .and_then(|entry| entry.set_password(&token))
            .map_err(|_| "Windows Credential Manager could not save the session token.".to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = token;
        Err("Session storage is supported only in the Windows desktop app.".to_string())
    }
}

#[tauri::command]
fn read_auth_token() -> Result<String, String> {
    read_stored_auth_token().ok_or_else(|| "No saved session.".to_string())
}

#[tauri::command]
fn clear_auth_token() -> Result<(), String> {
    #[cfg(windows)]
    {
        match keyring::Entry::new("F DORA", "auth-token").and_then(|entry| entry.get_password()) {
            Ok(_) => {
                keyring::Entry::new("F DORA", "auth-token")
                    .and_then(|entry| entry.delete_credential())
                    .map_err(|_| "Windows Credential Manager could not remove the session token.".to_string())?;
                Ok(())
            }
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Ok(()),
        }
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

fn main() {
    if handle_credential_setup_command() {
        return;
    }
    if handle_email_worker_command() {
        return;
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            save_smtp_credential,
            test_smtp_connection,
            save_auth_token,
            read_auth_token,
            clear_auth_token
        ])
        .setup(|app| {
            let api_process = match start_local_api(app.handle()) {
                Ok(child) => child,
                Err(error) => {
                    write_startup_log(&format!("API startup failed: {error}"));
                    None
                }
            };
            app.manage(ApiProcess(Mutex::new(api_process)));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building F DORA desktop application")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app_handle.try_state::<ApiProcess>() {
                    if let Ok(mut process) = state.0.lock() {
                        if let Some(mut managed) = process.take() {
                            let _ = managed.child.kill();
                            let _ = managed.child.wait();
                        }
                    }
                }
            }
        });
}
