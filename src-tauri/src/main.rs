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
    if env::var_os("DATABASE_URL").is_none() {
        eprintln!("F DORA: DATABASE_URL is not configured; automatic API startup is deferred.");
        return Ok(None);
    }

    let Some(executable) = find_api_executable(app) else {
        eprintln!("F DORA: fdora-api.exe was not found. Set FDORA_API_EXECUTABLE for development or bundle the API executable for release.");
        return Ok(None);
    };

    let mut command = Command::new(executable);
    command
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

fn main() {
    tauri::Builder::default()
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
