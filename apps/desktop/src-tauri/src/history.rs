//! Connection history: who connected, when, for how long, and how it ended.
//! A small JSON file next to the settings, newest first, at most 200 entries.

use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, sync::Mutex};

const MAX_ENTRIES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub started_ms: u64,
    pub duration_secs: u64,
    /// "incoming": someone connected to this computer. "outgoing": this computer viewed another.
    pub direction: String,
    /// "support" (code + approval) or "unattended" (trusted device + PIN).
    pub kind: String,
    pub peer_name: String,
    pub ended: String,
}

pub struct History {
    path: PathBuf,
    lock: Mutex<()>,
}

impl History {
    pub fn new(dir: &std::path::Path) -> Self {
        History {
            path: dir.join("history.json"),
            lock: Mutex::new(()),
        }
    }

    pub fn list(&self) -> Vec<Entry> {
        let _g = self.lock.lock().unwrap();
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn add(&self, e: Entry) {
        let mut all = self.list();
        let _g = self.lock.lock().unwrap();
        all.insert(0, e);
        all.truncate(MAX_ENTRIES);
        if let Some(dir) = self.path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let tmp = self.path.with_extension("json.tmp");
        if fs::write(&tmp, serde_json::to_vec_pretty(&all).unwrap_or_default()).is_ok() {
            let _ = fs::rename(tmp, &self.path);
        }
    }

    pub fn clear(&self) {
        let _g = self.lock.lock().unwrap();
        let _ = fs::remove_file(&self.path);
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_and_capped() {
        let dir = std::env::temp_dir().join(format!("opendesk-hist-{}", now_ms()));
        let h = History::new(&dir);
        for i in 0..(MAX_ENTRIES + 5) {
            h.add(Entry {
                started_ms: i as u64,
                duration_secs: 1,
                direction: "incoming".into(),
                kind: "support".into(),
                peer_name: format!("PC {i}"),
                ended: "done".into(),
            });
        }
        let all = h.list();
        assert_eq!(all.len(), MAX_ENTRIES);
        assert_eq!(all[0].peer_name, format!("PC {}", MAX_ENTRIES + 4));
        h.clear();
        assert!(h.list().is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
