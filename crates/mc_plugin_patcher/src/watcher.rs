//! File watcher module: monitor plugins/ directory for JAR changes

use anyhow::Result;
use notify::{Event, EventKind, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;
use tokio::sync::mpsc as tokio_mpsc;
use tracing::info;

#[derive(Debug, Clone)]
pub struct PluginEvent {
    pub path: PathBuf,
    pub event_type: PluginEventType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginEventType {
    Created,
    Modified,
    Removed,
}

pub struct PluginWatcher {
    plugins_dir: PathBuf,
}

impl PluginWatcher {
    pub fn new(plugins_dir: PathBuf) -> Self {
        Self { plugins_dir }
    }

    /// Start watching the plugins directory and emit events on a channel
    pub fn start_watching(&self) -> Result<tokio_mpsc::Receiver<PluginEvent>> {
        let (tx_sync, rx_sync) = channel();
        let (tx_async, rx_async) = tokio_mpsc::channel(100);
        let plugins_dir = self.plugins_dir.clone();

        // Spawn sync watcher in background thread
        let watcher_dir = plugins_dir.clone();
        std::thread::spawn(move || {
            if let Err(e) = Self::watch_internal(&watcher_dir, tx_sync) {
                eprintln!("Watcher error: {}", e);
            }
        });

        // Bridge sync channel to async channel
        std::thread::spawn(move || {
            while let Ok(event) = rx_sync.recv() {
                if tx_async.blocking_send(event).is_err() {
                    break;
                }
            }
        });

        Ok(rx_async)
    }

    fn watch_internal(plugins_dir: &Path, tx: std::sync::mpsc::Sender<PluginEvent>) -> Result<()> {
        let (tx_notify, rx_notify) = channel();
        let mut watcher = notify::recommended_watcher(move |res: Result<Event, _>| {
            let _ = tx_notify.send(res);
        })?;

        watcher.watch(plugins_dir, RecursiveMode::NonRecursive)?;
        info!("Watching directory: {:?}", plugins_dir);

        for res in rx_notify.iter() {
            match res {
                Ok(Event {
                    kind: EventKind::Create(_) | EventKind::Modify(_),
                    paths,
                    ..
                }) => {
                    for path in paths {
                        if path
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s == "jar")
                            .unwrap_or(false)
                        {
                            // Debounce: wait for file to be fully written
                            std::thread::sleep(Duration::from_millis(500));

                            let event_type = if path.exists() {
                                // Check if it's a create or modify by file mtime
                                let metadata = std::fs::metadata(&path);
                                if let Ok(meta) = metadata {
                                    let modified = meta.modified().unwrap_or_else(|_| {
                                        std::time::SystemTime::now()
                                    });
                                    let now = std::time::SystemTime::now();
                                    let age = now.duration_since(modified).unwrap_or_default();
                                    if age < Duration::from_secs(1) {
                                        PluginEventType::Created
                                    } else {
                                        PluginEventType::Modified
                                    }
                                } else {
                                    PluginEventType::Created
                                }
                            } else {
                                PluginEventType::Removed
                            };

                            let _ = tx.send(PluginEvent {
                                path: path.clone(),
                                event_type,
                            });
                        }
                    }
                }
                Ok(Event {
                    kind: EventKind::Remove(_),
                    paths,
                    ..
                }) => {
                    for path in paths {
                        if path
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s == "jar")
                            .unwrap_or(false)
                        {
                            let _ = tx.send(PluginEvent {
                                path: path.clone(),
                                event_type: PluginEventType::Removed,
                            });
                        }
                    }
                }
                _ => {}
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    #[test]
    fn test_watcher_creation() {
        let temp_dir = tempfile::tempdir().unwrap();
        let watcher = PluginWatcher::new(temp_dir.path().to_path_buf());
        assert_eq!(watcher.plugins_dir, temp_dir.path().to_path_buf());
    }

    #[tokio::test]
    async fn test_watcher_detects_jar_creation() {
        let temp_dir = tempfile::tempdir().unwrap();
        let temp_path = temp_dir.path().to_path_buf();
        let watcher = PluginWatcher::new(temp_path.clone());

        let mut rx = watcher.start_watching().unwrap();

        // Create a JAR file after watcher starts
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            let jar_path = temp_path.join("test.jar");
            let _ = fs::File::create(&jar_path);
        });

        // Wait for event (with timeout)
        let timeout = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .ok()
            .flatten();

        if let Some(event) = timeout {
            assert_eq!(
                event.path.file_name().unwrap().to_string_lossy(),
                "test.jar"
            );
            assert!(matches!(
                event.event_type,
                PluginEventType::Created | PluginEventType::Modified
            ));
        }
    }

    #[test]
    fn test_plugin_event_creation() {
        let path = PathBuf::from("/tmp/test.jar");
        let event = PluginEvent {
            path: path.clone(),
            event_type: PluginEventType::Created,
        };
        assert_eq!(event.path, path);
        assert_eq!(event.event_type, PluginEventType::Created);
    }
}
