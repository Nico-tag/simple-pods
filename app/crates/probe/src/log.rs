//! One log for screen and file, with seconds since the start on every line.

use bud_core::privacy::without;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Clone)]
pub struct Log {
    start: Instant,
    file: Arc<Mutex<File>>,
    /// The name of the pair. It stays on the screen and out of the file.
    name: Arc<Mutex<String>>,
    pub path: PathBuf,
}

impl Log {
    pub fn create() -> std::io::Result<Self> {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let name = format!("simple-pods-lab-{secs}.log");
        // Next to the program; if that folder is read-only, the temp folder.
        let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(&name)));
        let (path, file) = beside
            .and_then(|p| File::create(&p).ok().map(|f| (p, f)))
            .map(Ok)
            .unwrap_or_else(|| {
                let p = std::env::temp_dir().join(&name);
                File::create(&p).map(|f| (p, f))
            })?;
        let log = Log { start: Instant::now(), file: Arc::new(Mutex::new(file)), name: Arc::default(), path };
        log.quiet(&format!("bud-probe {} ({}) unix={secs}", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH));
        Ok(log)
    }

    pub fn ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    pub fn keep_out(&self, name: &str) {
        if let Ok(mut n) = self.name.lock() {
            name.clone_into(&mut n);
        }
    }

    /// File only.
    pub fn quiet(&self, text: &str) {
        let t = self.start.elapsed().as_secs_f32();
        let text = without(&self.name.lock().map(|n| n.clone()).unwrap_or_default(), text.trim_start_matches('\n'));
        if let Ok(mut f) = self.file.lock() {
            let _ = writeln!(f, "{t:9.3} {text}");
        }
    }

    /// Screen and file.
    pub fn say(&self, text: &str) {
        println!("{text}");
        self.quiet(text);
    }
}
