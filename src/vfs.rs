//! Virtual DOS filesystem. Never maps a simulated path to a host file operation.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Entry {
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub date: String,
    pub time: String,
    pub directory: bool,
}
impl Entry {
    pub fn full_name(&self) -> String {
        if self.ext.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.name, self.ext)
        }
    }
    pub fn listing(&self) -> String {
        let size = if self.directory {
            "<DIR>".to_owned()
        } else {
            self.size.to_string()
        };
        format!(
            "{:<8} {:<3} {:>10} {} {}",
            self.name, self.ext, size, self.date, self.time
        )
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Filesystem {
    pub directories: BTreeMap<String, Vec<Entry>>,
    #[serde(default)]
    pub children: BTreeMap<String, Vec<String>>,
}

pub fn normalize(cwd: &str, input: &str) -> String {
    let input = input.replace('/', "\\").to_uppercase();
    let joined = if input.as_bytes().get(1) == Some(&b':') {
        if input.len() == 2 {
            format!("{input}\\")
        } else {
            input
        }
    } else if input.starts_with('\\') {
        format!("C:{input}")
    } else {
        format!("{}\\{}", cwd.trim_end_matches('\\'), input)
    };
    let drive = joined.get(..2).filter(|s| s.ends_with(':')).unwrap_or("C:");
    let mut parts = Vec::new();
    for part in joined.get(2..).unwrap_or("").split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    format!("{drive}\\{}", parts.join("\\"))
}

pub fn split(path: &str) -> (String, String) {
    let pos = path.rfind('\\').unwrap_or(2);
    let dir = if pos == 2 {
        path[..3].to_owned()
    } else {
        path[..pos].to_owned()
    };
    (dir, path[pos + 1..].to_owned())
}

pub fn matches(pattern: &str, name: &str) -> bool {
    if pattern.is_empty() || pattern == "*.*" {
        return true;
    }
    let p = pattern.to_uppercase().into_bytes();
    let n = name.to_uppercase().into_bytes();
    let (mut i, mut j, mut star, mut mark) = (0, 0, None, 0);
    while j < n.len() {
        if i < p.len() && (p[i] == b'?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == b'*' {
            star = Some(i);
            i += 1;
            mark = j;
        } else if let Some(s) = star {
            i = s + 1;
            mark += 1;
            j = mark;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == b'*' {
        i += 1;
    }
    i == p.len()
}

impl Filesystem {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }
    pub fn get(&self, path: &str) -> Option<&Entry> {
        let (dir, name) = split(path);
        self.directories
            .get(&dir)?
            .iter()
            .find(|f| f.full_name().eq_ignore_ascii_case(&name))
    }
    pub fn list(&self, cwd: &str, arg: &str) -> (String, Vec<Entry>) {
        let path = normalize(cwd, arg);
        let (dir, pattern) = if self.directories.contains_key(&path) {
            (path, "*.*".to_owned())
        } else {
            split(&path)
        };
        let entries = self
            .directories
            .get(&dir)
            .map(|v| {
                v.iter()
                    .filter(|f| matches(&pattern, &f.full_name()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        (dir, entries)
    }
    pub fn delete(&mut self, path: &str) -> bool {
        let (dir, name) = split(path);
        if let Some(files) = self.directories.get_mut(&dir) {
            let before = files.len();
            files.retain(|f| f.directory || !matches(&name, &f.full_name()));
            return before != files.len();
        }
        false
    }
    pub fn copy(&mut self, source: &str, destination: &str, remove: bool) -> bool {
        let Some(mut entry) = self.get(source).cloned().filter(|e| !e.directory) else {
            return false;
        };
        let (dir, name) = if self.directories.contains_key(destination) {
            (destination.to_owned(), entry.full_name())
        } else {
            split(destination)
        };
        let Some(target) = self.directories.get_mut(&dir) else {
            return false;
        };
        if source == normalize(&dir, &name) {
            return false;
        }
        if let Some((n, e)) = name.rsplit_once('.') {
            entry.name = n.to_owned();
            entry.ext = e.to_owned();
        } else {
            entry.name = name;
            entry.ext.clear();
        }
        target.retain(|f| f.full_name() != entry.full_name());
        target.push(entry);
        if remove {
            self.delete(source);
        }
        true
    }
    pub fn mkdir(&mut self, path: &str) -> bool {
        if self.directories.contains_key(path) {
            return false;
        }
        let (dir, name) = split(path);
        if let Some(files) = self.directories.get_mut(&dir) {
            files.push(Entry {
                name: name.clone(),
                ext: String::new(),
                size: 0,
                date: "11-10-26".into(),
                time: "12:00p".into(),
                directory: true,
            });
            self.directories.insert(path.to_owned(), Vec::new());
            self.children.entry(dir).or_default().push(name);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traversal_stays_virtual() {
        assert_eq!(
            normalize("C:\\WINDOWS", "..\\..\\..\\etc/passwd"),
            "C:\\ETC\\PASSWD"
        );
        assert_eq!(normalize("C:\\WINDOWS", "\\DOS"), "C:\\DOS");
    }
    #[test]
    fn dos_wildcards() {
        assert!(matches("*.*", "DOS"));
        assert!(matches("*.bat", "AUTOEXEC.BAT"));
        assert!(!matches("*.SYS", "AUTOEXEC.BAT"));
    }
    #[test]
    fn root_split() {
        assert_eq!(
            split("C:\\AUTOEXEC.BAT"),
            ("C:\\".into(), "AUTOEXEC.BAT".into())
        );
    }
}
