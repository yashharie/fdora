#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    env,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, Command},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::{Manager, Runtime};

struct ApiProcess(Mutex<Option<Child>>);
#[cfg(windows)]
fn read_database_url() -> Option<String> {
    if let Ok(value) = env::var("DATABASE_URL") {
        if !value.trim().is_empty() {
            return Some(value);
        }
    }

    use keyring::Entry;
    match Entry::new("F DORA", "postgresql-connection")
        .and_then(|entry| entry.get_password())
    {
        Ok(value) if !value.trim().is_empty() => Some(value),
        Ok(_) => None,
        Err(error) => {
            eprintln!("F DORA: database credential is not available in Windows Credential Manager: {error}");
            None
        }
    }
}

#[cfg(not(windows))]
fn read_database_url() -> Option<String> {
    env::var("DATABASE_URL").ok()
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


fn find_api_executable<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<PathBuf> {
    if let Ok(path) = env::var("FDORA_API_EXECUTABLE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }

    app.path()
        .resource_dir()
        .ok()
        .map(|directory| directory.join("fdora-api.exe"))
        .filter(|path| path.is_file())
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
    Err("The API did not become ready within 20 seconds. Check that PostgreSQL is running and DATABASE_URL is configured.".to_string())
}

fn start_local_api<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<Option<Child>, String> {
    let Some(database_url) = read_database_url() else {
        eprintln!("F DORA: database credentials are not configured. Run scripts/setup-postgresql.ps1 once to connect an existing local PostgreSQL installation.");
        return Ok(None);
    };

    let Some(executable) = find_api_executable(app) else {
        eprintln!("F DORA: fdora-api.exe was not found. Set FDORA_API_EXECUTABLE for development or bundle the API executable for release.");
        return Ok(None);
    };

    let mut command = Command::new(executable);
    command
        .env("DATABASE_URL", database_url)
        .env("FDORA_API_HOST", "127.0.0.1")
        .env("FDORA_API_PORT", "8787");

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start the F DORA API: {error}"))?;

    if let Err(error) = wait_for_api(&mut child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }

    Ok(Some(child))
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

fn main() {
    if handle_credential_setup_command() {
        return;
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![save_smtp_credential])
        .setup(|app| {
            let api_process = match start_local_api(app.handle()) {
                Ok(child) => child,
                Err(error) => {
                    eprintln!("F DORA API startup warning: {error}");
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
                        if let Some(mut child) = process.take() {
                            let _ = child.kill();
                            let _ = child.wait();
                        }
                    }
                }
            }
        });
}
