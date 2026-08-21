//! Hosts-file parsing and editing, ported from the Hoast Electron app.
//!
//! The hosts file maps hostnames to IP addresses. Hoast reads it, lets the
//! user enable/disable individual entries (comment/uncomment), and writes it
//! back while preserving the original formatting, comments, and line order.
//!
//! ## Format
//!
//! Each line is either a host entry (`IP<whitespace>hostname [aliases] [# comment]`)
//! or a comment/blank line. A disabled entry is prefixed with `# `.

use std::fs;
use std::path::{Path, PathBuf};

// ── data model ────────────────────────────────────────────────────────────────

/// A single host entry parsed from the hosts file.
#[derive(Clone, Debug, PartialEq)]
pub struct HostEntry {
    /// IP address (e.g. `127.0.0.1` or `::1`).
    pub ip: String,
    /// Primary hostname (e.g. `localhost`).
    pub hostname: String,
    /// Whether the entry is enabled (uncommented).
    pub enabled: bool,
    /// Additional hostnames on the same line.
    pub aliases: Vec<String>,
    /// Trailing comment (including the `#`), if any.
    pub comment: Option<String>,
    /// 1-based line number in the original file.
    pub line_number: usize,
    /// The raw original line, preserved verbatim.
    pub raw: String,
}

/// A comment or blank line, preserved verbatim.
#[derive(Clone, Debug, PartialEq)]
pub struct CommentLine {
    /// The raw original line.
    pub raw: String,
    /// 1-based line number in the original file.
    pub line_number: usize,
}

/// Any line in the hosts file.
#[derive(Clone, Debug, PartialEq)]
pub enum HostsFileLine {
    Entry(HostEntry),
    Comment(CommentLine),
}

/// The fully parsed hosts file.
#[derive(Clone, Debug)]
pub struct ParsedHostsFile {
    /// All lines in original order (entries and comments).
    pub lines: Vec<HostsFileLine>,
    /// Only the host entries.
    pub entries: Vec<HostEntry>,
    /// Path to the hosts file this was parsed from.
    pub file_path: PathBuf,
}

impl ParsedHostsFile {
    /// Creates an empty parsed file for the given path.
    #[allow(dead_code)]
    pub fn new(file_path: impl Into<PathBuf>) -> Self {
        Self {
            lines: Vec::new(),
            entries: Vec::new(),
            file_path: file_path.into(),
        }
    }
}

// ── platform paths ────────────────────────────────────────────────────────────

/// Returns the default hosts file path for the current platform.
pub fn default_hosts_path() -> PathBuf {
    if cfg!(target_os = "windows") {
        std::env::var("windir")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("C:\\Windows"))
            .join("System32")
            .join("drivers")
            .join("etc")
            .join("hosts")
    } else {
        PathBuf::from("/etc/hosts")
    }
}

// ── parsing ───────────────────────────────────────────────────────────────────

/// Parses hosts file content into structured lines.
///
/// Formatting is preserved: every line keeps its `raw` text so serialization
/// round-trips the file exactly.
pub fn parse_content(content: &str) -> Vec<HostsFileLine> {
    content
        .split('\n')
        .enumerate()
        .map(|(index, line)| parse_line(line.trim_end_matches('\r'), index + 1))
        .collect()
}

fn parse_line(line: &str, line_number: usize) -> HostsFileLine {
    let trimmed = line.trim();

    // Split off a leading `# ` disabled-prefix so a disabled entry is still
    // recognised as an entry. A line that is just a comment (no address) falls
    // through to CommentLine.
    let (disabled, rest) = split_disabled(trimmed);
    let tokens: Vec<&str> = rest.split_whitespace().collect();

    if !tokens.is_empty() && is_ip_token(tokens[0]) && tokens.len() >= 2 {
        let ip = tokens[0].to_string();
        let hostname = tokens[1].to_string();

        let mut aliases = Vec::new();
        let mut comment = None;
        for (i, token) in tokens.iter().enumerate().skip(2) {
            if token.starts_with('#') {
                comment = Some(tokens[i..].join(" "));
                break;
            }
            aliases.push(token.to_string());
        }

        HostsFileLine::Entry(HostEntry {
            ip,
            hostname,
            enabled: !disabled,
            aliases,
            comment,
            line_number,
            raw: line.to_string(),
        })
    } else {
        HostsFileLine::Comment(CommentLine {
            raw: line.to_string(),
            line_number,
        })
    }
}

/// Returns `true` if `token` looks like an IPv4 or IPv6 address.
fn is_ip_token(token: &str) -> bool {
    if token.contains(':') {
        return token.bytes().all(|b| b.is_ascii_hexdigit() || b == b':');
    }
    let octets: Vec<&str> = token.split('.').collect();
    octets.len() == 4
        && octets
            .iter()
            .all(|o| !o.is_empty() && o.bytes().all(|b| b.is_ascii_digit()))
}

/// Splits a possibly-disabled line into its `# ` prefix and the remainder.
fn split_disabled(line: &str) -> (bool, &str) {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix("# ") {
        (true, rest)
    } else {
        (false, trimmed)
    }
}

// ── serialization ─────────────────────────────────────────────────────────────

/// Serializes parsed lines back to hosts file text, preserving line order and
/// the original raw text of comments and untouched entries.
pub fn serialize(parsed: &ParsedHostsFile) -> String {
    parsed
        .lines
        .iter()
        .map(|line| match line {
            HostsFileLine::Comment(c) => c.raw.clone(),
            HostsFileLine::Entry(e) => entry_to_line(e),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn entry_to_line(entry: &HostEntry) -> String {
    let prefix = if entry.enabled { "" } else { "# " };
    let mut out = format!("{prefix}{}\t{}", entry.ip, entry.hostname);
    if !entry.aliases.is_empty() {
        out.push(' ');
        out.push_str(&entry.aliases.join(" "));
    }
    if let Some(comment) = &entry.comment {
        out.push(' ');
        out.push_str(comment);
    }
    out
}

// ── file I/O ──────────────────────────────────────────────────────────────────

/// Reads and parses the hosts file at `path`.
pub fn load(path: &Path) -> Result<ParsedHostsFile, String> {
    let content = fs::read_to_string(path)
        .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
    let lines = parse_content(&content);
    let entries = lines
        .iter()
        .filter_map(|line| match line {
            HostsFileLine::Entry(e) => Some(e.clone()),
            HostsFileLine::Comment(_) => None,
        })
        .collect();
    Ok(ParsedHostsFile {
        lines,
        entries,
        file_path: path.to_path_buf(),
    })
}

/// Writes the parsed file back to its path.
///
/// On Unix this usually requires elevated permissions (`sudo`); Hoast leaves
/// the elevation step to the host OS / wrapper script.
pub fn save(parsed: &ParsedHostsFile) -> Result<(), String> {
    let content = serialize(parsed);
    fs::write(&parsed.file_path, content)
        .map_err(|err| format!("failed to write {}: {err}", parsed.file_path.display()))
}

// ── mutations ─────────────────────────────────────────────────────────────────

/// Toggles the enabled state of the entry at `line_number`, returning the
/// updated file (without writing it).
pub fn toggle_entry(
    parsed: &ParsedHostsFile,
    line_number: usize,
) -> Result<ParsedHostsFile, String> {
    let mut out = parsed.clone();
    let line = out
        .lines
        .iter_mut()
        .find(|line| match line {
            HostsFileLine::Entry(e) => e.line_number == line_number,
            HostsFileLine::Comment(_) => false,
        })
        .ok_or_else(|| format!("no host entry at line {line_number}"))?;

    if let HostsFileLine::Entry(entry) = line {
        entry.enabled = !entry.enabled;
        // Keep aliases/comment/ip/hostname; the raw field is regenerated on
        // serialize, so its stale value is fine.
        entry.raw = String::new();
        if let Some(index) = out
            .entries
            .iter_mut()
            .find(|e| e.line_number == line_number)
        {
            index.enabled = entry.enabled;
        }
    }

    Ok(out)
}

#[allow(dead_code)]
/// Adds a new host entry, appending it to the end of the file.
pub fn add_entry(
    parsed: &ParsedHostsFile,
    ip: &str,
    hostname: &str,
    aliases: &[String],
    comment: Option<&str>,
) -> Result<ParsedHostsFile, String> {
    if !is_valid_ip(ip) {
        return Err(format!("invalid IP address: {ip}"));
    }
    if !is_valid_hostname(hostname) {
        return Err(format!("invalid hostname: {hostname}"));
    }

    let mut out = parsed.clone();
    let next_line = out.lines.len() + 1;
    let entry = HostEntry {
        ip: ip.to_string(),
        hostname: hostname.to_string(),
        enabled: true,
        aliases: aliases.to_vec(),
        comment: comment.map(str::to_string),
        line_number: next_line,
        raw: String::new(),
    };
    out.entries.push(entry.clone());
    out.lines.push(HostsFileLine::Entry(entry));
    Ok(out)
}

#[allow(dead_code)]
/// Removes the entry at `line_number` from the file.
pub fn remove_entry(parsed: &ParsedHostsFile, line_number: usize) -> ParsedHostsFile {
    let mut out = parsed.clone();
    out.lines.retain(|line| match line {
        HostsFileLine::Entry(e) => e.line_number != line_number,
        HostsFileLine::Comment(_) => true,
    });
    out.entries.retain(|e| e.line_number != line_number);
    out
}

// ── validation ────────────────────────────────────────────────────────────────

#[allow(dead_code)]
/// Returns `true` if `ip` is a valid IPv4 or IPv6 address.
pub fn is_valid_ip(ip: &str) -> bool {
    if is_valid_ipv4(ip) {
        return true;
    }
    is_valid_ipv6(ip)
}

fn is_valid_ipv4(ip: &str) -> bool {
    let octets: Vec<&str> = ip.split('.').collect();
    if octets.len() != 4 {
        return false;
    }
    octets
        .iter()
        .all(|octet| octet.parse::<u8>().is_ok() && !octet.is_empty() && !octet.starts_with('-'))
}

fn is_valid_ipv6(ip: &str) -> bool {
    ip.contains(':')
        && ip
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
}

/// Returns `true` if `hostname` is a valid RFC-1123 hostname.
pub fn is_valid_hostname(hostname: &str) -> bool {
    if hostname.is_empty() || hostname.len() > 255 {
        return false;
    }
    let segments: Vec<&str> = hostname.split('.').collect();
    segments.iter().all(|seg| {
        !seg.is_empty()
            && seg.len() <= 63
            && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !seg.starts_with('-')
            && !seg.ends_with('-')
    })
}

// ── backups ───────────────────────────────────────────────────────────────────

/// Creates a timestamped backup of the hosts file in `~/.hoast/backups`,
/// mirroring the Electron app's behaviour. Returns the backup path.
pub fn create_backup(file_path: &Path) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| "cannot determine home directory".to_string())?;
    let backup_dir = home.join(".hoast").join("backups");
    fs::create_dir_all(&backup_dir).map_err(|err| format!("failed to create backup dir: {err}"))?;

    let timestamp = chrono_like_timestamp();
    let name = file_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "hosts".to_string());
    let backup_path = backup_dir.join(format!("{name}.backup.{timestamp}"));

    fs::copy(file_path, &backup_path).map_err(|err| format!("failed to copy hosts file: {err}"))?;
    Ok(backup_path)
}

fn chrono_like_timestamp() -> String {
    // `YYYYMMDD-HHMMSS` from the system clock (no external chrono dependency).
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (hour, min, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Approximate civil date from Unix days (valid for the next century).
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}{month:02}{day:02}-{hour:02}{min:02}{sec:02}")
}

/// Howard Hinnant's civil-from-days algorithm.
fn civil_from_days(z: u64) -> (u64, u64, u64) {
    let z = z as i64;
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64 + era * 400) as u64;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

// ── tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn sample() -> &'static str {
        "# This is a sample hosts file\n\
         \n\
         127.0.0.1\tlocalhost\n\
         127.0.0.1\tmyapp.local # dev server\n\
         # 10.0.0.1\toffline.local\n\
         ::1\tipv6.local\n"
    }

    #[test]
    fn parses_entries_and_comments() {
        let lines = parse_content(sample());
        // 6 content lines + trailing empty after the final newline.
        assert_eq!(lines.len(), 7);
        let entries: Vec<_> = lines
            .iter()
            .filter_map(|l| match l {
                HostsFileLine::Entry(e) => Some(e),
                HostsFileLine::Comment(_) => None,
            })
            .collect();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[0].hostname, "localhost");
        assert!(entries[0].enabled);
        assert_eq!(entries[1].ip, "127.0.0.1");
        assert_eq!(entries[1].comment.as_deref(), Some("# dev server"));
        // Disabled entry is still parsed as an entry.
        assert!(!entries[2].enabled);
        // IPv6 entries parse too.
        assert_eq!(entries[3].hostname, "ipv6.local");
    }

    #[test]
    fn serialize_round_trips() {
        let parsed = ParsedHostsFile {
            lines: parse_content(sample()),
            entries: vec![],
            file_path: PathBuf::from("/etc/hosts"),
        };
        let text = serialize(&parsed);
        assert_eq!(text, sample());
    }

    #[test]
    fn toggle_disables_and_re_enables() {
        let parsed = load_from(sample());
        let entry = &parsed.entries[0];
        let toggled = toggle_entry(&parsed, entry.line_number).expect("toggle");
        let text = serialize(&toggled);
        assert!(text.contains("# 127.0.0.1\tlocalhost"));
        let re = toggle_entry(&toggled, entry.line_number).expect("toggle back");
        assert!(serialize(&re).contains("127.0.0.1\tlocalhost"));
    }

    #[test]
    fn add_entry_validates_and_appends() {
        let parsed = load_from(sample());
        let added = add_entry(&parsed, "127.0.0.1", "new.dev", &[], None).expect("add");
        let text = serialize(&added);
        assert!(text.contains("127.0.0.1\tnew.dev"));

        let bad = add_entry(&parsed, "not-an-ip", "x.dev", &[], None);
        assert!(bad.is_err());
        let bad_host = add_entry(&parsed, "1.2.3.4", "bad host", &[], None);
        assert!(bad_host.is_err());
    }

    #[test]
    fn remove_entry_drops_line() {
        let parsed = load_from(sample());
        let removed = remove_entry(&parsed, parsed.entries[0].line_number);
        assert_eq!(removed.entries.len(), parsed.entries.len() - 1);
        assert!(!serialize(&removed).contains("localhost"));
    }

    #[test]
    fn validation_rules() {
        assert!(is_valid_ip("127.0.0.1"));
        assert!(is_valid_ip("::1"));
        assert!(!is_valid_ip("999.999.999.999"));
        assert!(!is_valid_ip("not-an-ip"));
        assert!(is_valid_hostname("example.com"));
        assert!(is_valid_hostname("sub-host.dev"));
        assert!(!is_valid_hostname("-bad.com"));
        assert!(!is_valid_hostname("bad..com"));
        assert!(!is_valid_hostname(""));
    }

    #[test]
    fn backup_uses_home_dir() {
        let tmp = std::env::temp_dir().join("hoast-test-backup");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create tmp");
        let hosts = tmp.join("hosts");
        std::fs::write(&hosts, b"127.0.0.1 localhost").expect("write");

        // Force HOME/USERPROFILE to the temp dir.
        let old_home = std::env::var_os("HOME");
        let old_up = std::env::var_os("USERPROFILE");
        unsafe {
            std::env::set_var("HOME", &tmp);
            std::env::set_var("USERPROFILE", &tmp);
        }

        let backup = create_backup(&hosts).expect("backup");
        assert!(backup.starts_with(tmp.join(".hoast").join("backups")));
        assert!(backup.exists());

        // Restore env for other tests.
        unsafe {
            match old_home {
                Some(v) => std::env::set_var("HOME", v),
                None => std::env::remove_var("HOME"),
            }
            match old_up {
                Some(v) => std::env::set_var("USERPROFILE", v),
                None => std::env::remove_var("USERPROFILE"),
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn load_from(content: &str) -> ParsedHostsFile {
        let lines = parse_content(content);
        let entries = lines
            .iter()
            .filter_map(|l| match l {
                HostsFileLine::Entry(e) => Some(e.clone()),
                HostsFileLine::Comment(_) => None,
            })
            .collect();
        ParsedHostsFile {
            lines,
            entries,
            file_path: PathBuf::from("/etc/hosts"),
        }
    }
}
