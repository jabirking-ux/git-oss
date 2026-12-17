//! Git configuration parser and .gitignore matching.

use std::collections::BTreeMap;

/// Parsed Git configuration file.
#[derive(Debug, Clone, Default)]
pub struct GitConfig {
    entries: BTreeMap<String, String>,
}

impl GitConfig {
    /// Parses a `.git/config` or `.gitconfig` string.
    pub fn parse(input: &str) -> Self {
        let mut entries = BTreeMap::new();
        let mut current_section = String::new();

        for raw_line in input.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                let inner = &line[1..line.len() - 1].trim();
                if let Some((sec, sub)) = inner.split_once(' ') {
                    let sub_clean = sub.trim().trim_matches('"');
                    current_section = format!("{}.{}", sec.trim().to_lowercase(), sub_clean);
                } else {
                    current_section = inner.to_lowercase();
                }
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = if current_section.is_empty() {
                    k.trim().to_lowercase()
                } else {
                    format!("{current_section}.{}", k.trim().to_lowercase())
                };
                entries.insert(key, v.trim().to_owned());
            }
        }
        Self { entries }
    }

    /// Gets a configuration value by `section.key` (case-insensitive section/key).
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(&key.to_lowercase()).map(String::as_str)
    }
}

/// Checks if `path` matches any `.gitignore` pattern in `patterns`.
pub fn is_ignored(path: &str, patterns: &[&str]) -> bool {
    let file_name = path.rsplit('/').next().unwrap_or(path);
    for pat in patterns {
        let p = pat.trim();
        if p.is_empty() || p.starts_with('#') {
            continue;
        }
        if let Some(suffix) = p.strip_prefix('*') {
            if file_name.ends_with(suffix) {
                return true;
            }
        } else if p.ends_with('/') {
            let dir = p.trim_end_matches('/');
            if path.split('/').any(|seg| seg == dir) {
                return true;
            }
        } else if file_name == p || path == p {
            return true;
        }
    }
    false
}
