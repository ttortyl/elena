// Plugin scanner: discovers installed plugins and builds a registry.
// Currently supports LV2. CLAP/VST3 slots ready when hosts are implemented.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A discovered plugin entry in the registry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginEntry {
    pub name: String,
    pub vendor: String,
    pub format: PluginFormat,
    pub path: PathBuf,
    /// LV2 URI, CLAP ID, or VST3 class ID.
    pub identifier: String,
    /// Number of audio inputs.
    pub audio_inputs: u32,
    /// Number of audio outputs.
    pub audio_outputs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginFormat {
    Lv2,
    Clap,
    Vst3,
}

/// The plugin registry: all discovered plugins, indexed by format and identifier.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginRegistry {
    pub entries: Vec<PluginEntry>,
}

impl PluginRegistry {
    pub fn new() -> Self { Self { entries: Vec::new() } }

    /// Scan a directory for LV2 bundles.
    pub fn scan_lv2_dir(&mut self, dir: &Path) -> usize {
        let mut added = 0;
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    added += self.scan_lv2_bundle(&path);
                }
            }
        }
        added
    }

    /// Scan a single LV2 bundle directory.
    fn scan_lv2_bundle(&mut self, dir: &Path) -> usize {
        // LV2 bundles have a manifest.ttl file
        let manifest = dir.join("manifest.ttl");
        if !manifest.exists() { return 0; }

        let mut added = 0;
        if let Ok(content) = std::fs::read_to_string(&manifest) {
            // Parse Turtle — look for a lv2:Plugin entries
            for line in content.lines() {
                let line = line.trim();
                // Look for: <http://...> a lv2:Plugin
                if line.contains("a lv2:Plugin") || line.contains("a doap:Project") {
                    // Extract URI from previous line or same line
                    if let Some(uri) = extract_uri(line) {
                        let name = extract_name(&content, &uri)
                            .unwrap_or_else(|| dir.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default());
                        let vendor = extract_vendor(&content).unwrap_or_default();

                        // Don't add duplicates
                        if !self.entries.iter().any(|e| e.identifier == uri) {
                            self.entries.push(PluginEntry {
                                name,
                                vendor,
                                format: PluginFormat::Lv2,
                                path: dir.to_path_buf(),
                                identifier: uri,
                                audio_inputs: 2,  // default stereo
                                audio_outputs: 2,
                            });
                            added += 1;
                        }
                    }
                }
            }
        }
        added
    }

    /// Scan standard LV2 paths.
    pub fn scan_standard_lv2(&mut self) -> usize {
        let mut added = 0;
        for base in standard_lv2_dirs() {
            added += self.scan_lv2_dir(&base);
        }
        added
    }

    /// Find plugins by format.
    pub fn by_format(&self, format: PluginFormat) -> Vec<&PluginEntry> {
        self.entries.iter().filter(|e| e.format == format).collect()
    }

    /// Find a specific plugin by identifier.
    pub fn find(&self, identifier: &str) -> Option<&PluginEntry> {
        self.entries.iter().find(|e| e.identifier == identifier)
    }

    /// Total plugin count.
    pub fn len(&self) -> usize { self.entries.len() }
    pub fn is_empty(&self) -> bool { self.entries.is_empty() }
}

// ── Turtle parser helpers ────────────────────────────────────────

fn extract_uri(line: &str) -> Option<String> {
    // Look for <uri> pattern
    let start = line.find('<')?;
    let end = line[start..].find('>')?;
    Some(line[start + 1..start + end].to_string())
}

fn extract_name(content: &str, uri: &str) -> Option<String> {
    for line in content.lines() {
        if line.contains(uri) || line.contains("doap:name") {
            if let Some(start) = line.find('"') {
                let rest = &line[start + 1..];
                if let Some(end) = rest.find('"') {
                    return Some(rest[..end].to_string());
                }
            }
        }
    }
    None
}

fn extract_vendor(content: &str) -> Option<String> {
    for line in content.lines() {
        if line.contains("doap:developer") || line.contains("lv2:project") {
            // Try to find a name on the same or next line
            if let Some(start) = line.rfind('"') {
                let before = &line[..start];
                if let Some(q) = before.rfind('"') {
                    return Some(before[q + 1..start].to_string());
                }
            }
        }
    }
    None
}

fn standard_lv2_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    // Common LV2 paths on Linux
    for base in &["/usr/lib/lv2", "/usr/local/lib/lv2", "/usr/lib64/lv2"] {
        let p = PathBuf::from(base);
        if p.exists() { dirs.push(p); }
    }
    // User LV2 path
    if let Ok(home) = std::env::var("HOME") {
        let user_lv2 = PathBuf::from(home).join(".lv2");
        if user_lv2.exists() { dirs.push(user_lv2); }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_empty_registry() {
        let reg = PluginRegistry::new();
        assert!(reg.is_empty());
        assert_eq!(reg.len(), 0);
    }

    #[test]
    fn test_add_entry() {
        let mut reg = PluginRegistry::new();
        reg.entries.push(PluginEntry {
            name: "Test".into(), vendor: "Vendor".into(),
            format: PluginFormat::Lv2, path: "/tmp".into(),
            identifier: "urn:test".into(),
            audio_inputs: 2, audio_outputs: 2,
        });
        assert_eq!(reg.len(), 1);
        assert!(reg.find("urn:test").is_some());
        assert!(reg.find("nonexistent").is_none());
    }

    #[test]
    fn test_by_format() {
        let mut reg = PluginRegistry::new();
        reg.entries.push(PluginEntry {
            name: "LV2".into(), vendor: "V".into(),
            format: PluginFormat::Lv2, path: "/tmp".into(),
            identifier: "lv2:1".into(),
            audio_inputs: 2, audio_outputs: 2,
        });
        reg.entries.push(PluginEntry {
            name: "CLAP".into(), vendor: "V".into(),
            format: PluginFormat::Clap, path: "/tmp".into(),
            identifier: "clap:1".into(),
            audio_inputs: 2, audio_outputs: 2,
        });
        assert_eq!(reg.by_format(PluginFormat::Lv2).len(), 1);
        assert_eq!(reg.by_format(PluginFormat::Clap).len(), 1);
        assert_eq!(reg.by_format(PluginFormat::Vst3).len(), 0);
    }
}
