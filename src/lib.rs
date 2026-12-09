//! SigmaOS-docs — documentation indexer.
//!
//! Scans man-page directories and doc trees, extracts man-page
//! headers (`.TH`), builds a searchable index, and reports
//! coverage per section. Inspired by `man -k`/`apropos` and
//! docbook indexing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Configuration for SigmaOS-docs
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub version: String,
    pub man_dirs: Vec<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            version: String::from("0.1.0"),
            man_dirs: vec![
                PathBuf::from("/usr/share/man"),
                PathBuf::from("/usr/local/share/man"),
            ],
        }
    }
}

/// A man page entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManPage {
    pub name: String,
    pub section: String,
    pub title: String,
    pub description: String,
    pub path: PathBuf,
    pub compressed: bool,
}

/// Parse a `.TH` line: `.TH TITLE SECTION DATE SOURCE MANUAL`.
pub fn parse_th(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    let rest = t.strip_prefix(".TH")?;
    let mut it = rest.split_whitespace();
    let title_raw = it.next()?.to_string();
    let section = it
        .next()?
        .trim_matches(|c| c == '(' || c == ')' || c == '"')
        .to_string();
    let title = title_raw.trim_matches('"').to_string();
    Some((title, section))
}

/// Extract the first `.SH NAME` section's one-line description.
pub fn parse_name_section(text: &str) -> String {
    let mut in_name = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with(".SH") {
            if in_name {
                break;
            }
            in_name = t.contains("NAME");
            continue;
        }
        if in_name && !t.is_empty() && !t.starts_with('.') {
            // "name \- description" or "name - description"
            if let Some((_, desc)) = t.split_once("\\-").or_else(|| t.split_once(" - ")) {
                return desc.trim().to_string();
            }
            return t.to_string();
        }
    }
    String::new()
}

/// Scan a man dir (handles man1/, man1.gz etc).
pub fn scan_man_dir(dir: &Path) -> Vec<ManPage> {
    let mut out = Vec::new();
    let Ok(sections) = std::fs::read_dir(dir) else {
        return out;
    };
    for sec in sections.flatten() {
        let sp = sec.path();
        if !sp.is_dir() {
            continue;
        }
        let sec_name = sp
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let section = sec_name.trim_start_matches("man").to_string();
        let Ok(files) = std::fs::read_dir(&sp) else {
            continue;
        };
        for f in files.flatten() {
            let p = f.path();
            let fname = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            // name.section[.gz]
            let base = fname.trim_end_matches(".gz");
            let Some((name, _)) = base.rsplit_once('.') else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let (title, real_section) =
                read_th(&p).unwrap_or_else(|| (name.to_string(), section.clone()));
            let desc = read_desc(&p);
            out.push(ManPage {
                name: name.to_string(),
                section: if real_section.is_empty() {
                    section.clone()
                } else {
                    real_section
                },
                title,
                description: desc,
                path: p,
                compressed: fname.ends_with(".gz"),
            });
        }
    }
    out
}

fn read_th(path: &Path) -> Option<(String, String)> {
    let text = read_maybe_gz(path)?;
    for line in text.lines().take(60) {
        if let Some(r) = parse_th(line) {
            return Some(r);
        }
    }
    None
}

fn read_desc(path: &Path) -> String {
    read_maybe_gz(path)
        .map(|t| parse_name_section(&t))
        .unwrap_or_default()
}

fn read_maybe_gz(path: &Path) -> Option<String> {
    if path.extension().and_then(|e| e.to_str()) == Some("gz") {
        let out = std::process::Command::new("gzip")
            .args(["-dc"])
            .arg(path)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        String::from_utf8(out.stdout).ok()
    } else {
        std::fs::read_to_string(path).ok()
    }
}

/// Search index over scanned pages.
#[derive(Debug, Default)]
pub struct DocIndex {
    pages: Vec<ManPage>,
}

impl DocIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_pages(&mut self, pages: Vec<ManPage>) {
        self.pages.extend(pages);
    }

    pub fn pages(&self) -> &[ManPage] {
        &self.pages
    }

    /// apropos-style keyword search over name+description.
    pub fn search(&self, query: &str) -> Vec<&ManPage> {
        let q = query.to_lowercase();
        self.pages
            .iter()
            .filter(|p| {
                p.name.to_lowercase().contains(&q)
                    || p.description.to_lowercase().contains(&q)
                    || p.title.to_lowercase().contains(&q)
            })
            .collect()
    }

    /// Count per section.
    pub fn section_counts(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for p in &self.pages {
            *m.entry(p.section.clone()).or_default() += 1;
        }
        m
    }
}

/// Initialise the SigmaOS-docs component
pub fn init(config: Config) -> Result<String, String> {
    if !config.enabled {
        return Err(String::from("Component is disabled"));
    }
    Ok(format!("SigmaOS-docs v{} initialised", config.version))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = Config::default();
        assert!(config.enabled);
    }

    #[test]
    fn test_init_success() {
        assert!(init(Config::default()).is_ok());
    }

    #[test]
    fn test_init_disabled() {
        let config = Config {
            enabled: false,
            ..Default::default()
        };
        assert!(init(config).is_err());
    }

    #[test]
    fn parses_th() {
        assert_eq!(
            parse_th(".TH LS 1 2024-01-01 GNU 1.0 \"User Commands\""),
            Some(("LS".into(), "1".into()))
        );
        assert_eq!(parse_th("not a th"), None);
    }

    #[test]
    fn parses_name_section() {
        let text = ".TH FOO 1\n.SH NAME\nfoo \\- does foo things\n.SH SYNOPSIS\nfoo [x]\n";
        assert_eq!(parse_name_section(text), "does foo things");
    }

    #[test]
    fn index_search() {
        let mut idx = DocIndex::new();
        idx.add_pages(vec![ManPage {
            name: "ls".into(),
            section: "1".into(),
            title: "LS".into(),
            description: "list directory contents".into(),
            path: PathBuf::from("/usr/share/man/man1/ls.1.gz"),
            compressed: true,
        }]);
        assert_eq!(idx.search("directory").len(), 1);
        assert_eq!(idx.search("zzz").len(), 0);
    }
}
