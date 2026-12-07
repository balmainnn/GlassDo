use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 256 * 1024;

static LOGGER: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

pub fn init(data_dir: &std::path::Path) {
    let _ = fs::create_dir_all(data_dir);
    let log_path = data_dir.join("glassdo.log");
    let _ = LOGGER.set(Mutex::new(Some(log_path)));
}

pub fn log_info(msg: &str) {
    write_line("INFO", msg);
}

pub fn log_warn(msg: &str) {
    write_line("WARN", msg);
}

pub fn log_error(msg: &str) {
    write_line("ERROR", msg);
}

fn write_line(level: &str, msg: &str) {
    let Some(lock) = LOGGER.get() else {
        return;
    };
    let Ok(guard) = lock.lock() else {
        return;
    };
    let Some(path) = guard.as_ref() else {
        return;
    };

    if let Ok(meta) = fs::metadata(path) {
        if meta.len() >= MAX_LOG_BYTES {
            let backup = path.with_extension("log.1");
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(path, backup);
        }
    }

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{secs}] [{level}] {msg}");
    } else if let Ok(mut file) = File::create(path) {
        let _ = writeln!(file, "[{secs}] [{level}] {msg}");
    }
}
