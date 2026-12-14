//! `--verify`: every written screen is drawn by the client's own parser and painter (`interface_viewer`).
//!
//! A parse error fails the run; pictures the viewer cannot read are warnings. The viewer loads `common.css` of the
//! theme folder before the screen's own style file, like the game.
//!
//! Original counterpart: `VerificationResult` and `verify_screens` of `generate-classic-theme.py`.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use regex::Regex;

use super::pictures::PictureCatalogue;

/// How long one screen may take to draw.
const VIEWER_TIMEOUT: Duration = Duration::from_secs(120);
/// How many viewers run at the same time.
const VIEWER_WORKERS: usize = 4;

static WARNING_PICTURE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)([a-z]:/[^:'"]+?\.(?:tga|sub|dds|png|jpg))"#).expect("valid pattern"));

/// What the viewer said about the screens.
#[derive(Debug, Clone, Default)]
pub struct VerificationResult {
    /// Screens drawn without a warning, in screen order.
    pub clean: Vec<String>,
    /// (screen, warning lines), in screen order.
    pub with_warnings: Vec<(String, Vec<String>)>,
    /// (screen, last output lines), in screen order.
    pub failed: Vec<(String, Vec<String>)>,
    pub viewer: String,
    pub surface_size: [u32; 2],
}

impl VerificationResult {
    /// Picture path (lower case) -> the first warning line that names it.
    pub fn warned_pictures(&self) -> BTreeMap<String, String> {
        let mut found = BTreeMap::new();
        for (_, warnings) in &self.with_warnings {
            for line in warnings {
                for captures in WARNING_PICTURE_PATTERN.captures_iter(line) {
                    found.entry(PictureCatalogue::key(&captures[1])).or_insert_with(|| line.trim().to_string());
                }
            }
        }
        found
    }
}

/// Where the viewer and its output live.
#[derive(Debug, Clone)]
pub struct ViewerSetup {
    pub viewer_path: PathBuf,
    pub theme_folder: PathBuf,
    /// The viewer runs here (the client finds its assets relative to `src/`).
    pub working_folder: PathBuf,
    pub preview_folder: PathBuf,
    pub surface_size: [u32; 2],
}

/// (exit code, non-blank output lines) of one viewer run.
fn run_viewer(setup: &ViewerSetup, screen_name: &str) -> (i32, Vec<String>) {
    let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let preview = absolute(&setup.preview_folder).join(format!("{screen_name}.png"));
    let spawned = Command::new(absolute(&setup.viewer_path))
        .arg(absolute(&setup.theme_folder))
        .arg(screen_name)
        .arg(preview)
        .arg(setup.surface_size[0].to_string())
        .arg(setup.surface_size[1].to_string())
        .current_dir(&setup.working_folder)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match spawned {
        Ok(child) => child,
        Err(spawn_error) => return (1, vec![format!("başlatılamadı: {spawn_error}")]),
    };
    let read_all = |stream: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut stream) = stream {
                let _ = stream.read_to_end(&mut bytes);
            }
            String::from_utf8_lossy(&bytes).into_owned()
        })
    };
    let standard_output = read_all(child.stdout.take().map(|stream| Box::new(stream) as Box<dyn Read + Send>));
    let standard_error = read_all(child.stderr.take().map(|stream| Box::new(stream) as Box<dyn Read + Send>));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < VIEWER_TIMEOUT => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let output = format!("{}\n{}", standard_output.join().unwrap_or_default(), standard_error.join().unwrap_or_default());
    let Some(status) = status else {
        return (1, vec![format!("zaman aşımı ({} sn)", VIEWER_TIMEOUT.as_secs())]);
    };
    let lines = output.lines().filter(|line| !line.trim().is_empty()).map(str::to_string).collect();
    (status.code().unwrap_or(1), lines)
}

/// Draws every screen of `screen_names` with the viewer, a few at a time.
pub fn verify_screens(screen_names: &[String], setup: &ViewerSetup) -> std::io::Result<VerificationResult> {
    std::fs::create_dir_all(&setup.preview_folder)?;
    let next = AtomicUsize::new(0);
    let mut outcomes: Vec<Option<(i32, Vec<String>)>> = vec![None; screen_names.len()];
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..VIEWER_WORKERS.min(screen_names.len()))
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(screen_name) = screen_names.get(index) else {
                            break done;
                        };
                        done.push((index, run_viewer(setup, screen_name)));
                    }
                })
            })
            .collect();
        for worker in workers {
            for (index, outcome) in worker.join().expect("viewer worker does not panic") {
                outcomes[index] = Some(outcome);
            }
        }
    });
    let mut result = VerificationResult { viewer: setup.viewer_path.display().to_string(), surface_size: setup.surface_size, ..VerificationResult::default() };
    for (screen_name, outcome) in screen_names.iter().zip(outcomes) {
        let (code, lines) = outcome.expect("every screen ran");
        let warnings: Vec<String> = lines.iter().filter(|line| line.contains("uyarı:")).cloned().collect();
        if code != 0 {
            let tail = lines[lines.len().saturating_sub(3)..].to_vec();
            result.failed.push((screen_name.clone(), if tail.is_empty() { vec![format!("çıkış kodu {code}")] } else { tail }));
        } else if !warnings.is_empty() {
            result.with_warnings.push((screen_name.clone(), warnings));
        } else {
            result.clean.push(screen_name.clone());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warned_pictures_keep_the_first_line() {
        let result = VerificationResult {
            with_warnings: vec![
                ("a".into(), vec!["uyarı: D:/Ymir Work/A.tga okunamadı ".into()]),
                ("b".into(), vec!["uyarı: d:/ymir work/a.tga yine".into(), "uyarı: c:/x/b.sub".into()]),
            ],
            ..VerificationResult::default()
        };
        let warned = result.warned_pictures();
        assert_eq!(warned.len(), 2);
        assert_eq!(warned["d:/ymir work/a.tga"], "uyarı: D:/Ymir Work/A.tga okunamadı");
    }
}
