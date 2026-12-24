//! VCDS label-file (`.lbl`) parser with `REDIRECT` chain resolution.
//!
//! Grounded in the published Ross-Tech label-file redirection rules and
//! real VCDS `.lbl` examples:
//! - `;` starts a comment (to end of line); blank lines are ignored.
//! - Measurement-block lines: `BBB,F,Text[,extra…]` where `BBB` is the
//!   block number (1…), `F` is `0` for the block title and `1..=N` for
//!   the field labels; an `A` prefix (`ABBB,F,…`) marks adaptation-channel
//!   lines.
//! - `REDIRECT,<target file>,<pattern>[,<pattern>…]` lines. Bare patterns
//!   without `-`/`?`/`*` (e.g. `BH`) match the part-number suffix;
//!   wildcard-free patterns match the full normalized part number; `?`
//!   matches one character and `*` any run.
//! - Part-number lookup order: `<PN>.LBL`, then the generic
//!   `<PN without its suffix>.LBL`, then `<first two characters>-<address>.LBL`
//!   when an address is supplied. Matching redirect chains are followed
//!   up to 10 hops with cycle detection; when no redirect matches, the
//!   file's own blocks apply.

use crate::transport::{Error, Result};

/// One labelled field inside a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelField {
    /// 0 = block title, 1..=N = field labels.
    pub field: u8,
    pub text: String,
    /// Further comma-separated columns (sensor id, range/spec notes, …).
    pub extra: Vec<String>,
}

/// A merged measurement or adaptation block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelBlock {
    pub block: u16,
    /// True for `A`-prefixed adaptation-channel lines.
    pub adaptation: bool,
    pub fields: Vec<LabelField>,
}

impl LabelBlock {
    pub fn field(&self, field: u8) -> Option<&LabelField> {
        self.fields.iter().find(|f| f.field == field)
    }

    pub fn text(&self, field: u8) -> Option<&str> {
        self.field(field).map(|f| f.text.as_str())
    }

    pub fn title(&self) -> Option<&str> {
        self.text(0)
    }

    /// `"Title: field1 | field2 | …"`.
    pub fn summary(&self) -> String {
        let fields: Vec<&str> = self
            .fields
            .iter()
            .filter(|f| f.field != 0)
            .map(|f| f.text.as_str())
            .collect();
        match self.title() {
            Some(title) if !title.is_empty() => format!("{title}: {}", fields.join(" | ")),
            _ => fields.join(" | "),
        }
    }
}

/// One `REDIRECT,<target>,<pattern>,…` line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redirect {
    pub target: String,
    pub patterns: Vec<String>,
}

/// Parsed `.lbl` file content.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LblFile {
    pub blocks: Vec<LabelBlock>,
    pub redirects: Vec<Redirect>,
}

impl LblFile {
    /// Parse one `.lbl` document.
    ///
    /// Real-world label archives (especially legacy community dumps) contain
    /// occasional malformed block lines such as `116,,Control Status`,
    /// `24,Vacant`, `081,0*End …` or a bare `2`. Those lines are skipped so
    /// one bad line does not reject an otherwise valid file. A file with no
    /// valid blocks or redirects and at least one malformed block line is
    /// still rejected, and malformed `REDIRECT` lines remain hard errors.
    pub fn parse(input: &str) -> Result<Self> {
        let mut blocks: Vec<LabelBlock> = Vec::new();
        let mut redirects: Vec<Redirect> = Vec::new();
        let mut malformed = 0usize;
        for (idx, raw) in input.lines().enumerate() {
            let line_no = idx + 1;
            let line = raw.trim_start_matches('\u{feff}');
            let line = match line.split_once(';') {
                Some((before, _)) => before,
                None => line,
            }
            .trim();
            if line.is_empty() {
                continue;
            }
            if line
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("redirect"))
            {
                let parts: Vec<&str> = line.split(',').map(str::trim).collect();
                if parts.len() < 3 || parts[1].is_empty() {
                    return Err(Error::Protocol(format!(
                        "lbl line {line_no}: malformed REDIRECT line"
                    )));
                }
                let patterns: Vec<String> = parts[2..]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .map(|p| p.to_string())
                    .collect();
                if patterns.is_empty() {
                    return Err(Error::Protocol(format!(
                        "lbl line {line_no}: REDIRECT without patterns"
                    )));
                }
                redirects.push(Redirect {
                    target: parts[1].to_string(),
                    patterns,
                });
                continue;
            }
            let starts_digit = line
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_digit())
                || ((line.starts_with('A') || line.starts_with('a'))
                    && line
                        .as_bytes()
                        .get(1)
                        .is_some_and(|b| b.is_ascii_digit()));
            if !starts_digit {
                // Other headers/directives in label files are tolerated.
                continue;
            }
            let parts: Vec<&str> = line.split(',').map(str::trim).collect();
            let block_str = parts[0];
            let adaptation = block_str.starts_with('A') || block_str.starts_with('a');
            let block_digits = block_str
                .strip_prefix(['A', 'a'])
                .unwrap_or(block_str);
            let Ok(block) = block_digits.parse::<u16>() else {
                malformed += 1;
                continue;
            };
            let field_str = parts.get(1).copied().unwrap_or("");
            let Ok(field) = field_str.parse::<u8>() else {
                malformed += 1;
                continue;
            };
            if parts.len() < 3 {
                malformed += 1;
                continue;
            }
            let mut extra: Vec<String> = parts[3..].iter().map(|s| s.to_string()).collect();
            while extra.last().is_some_and(|s| s.is_empty()) {
                extra.pop();
            }
            let label_field = LabelField {
                field,
                text: parts[2].to_string(),
                extra,
            };
            if let Some(existing) = blocks
                .iter_mut()
                .find(|b| b.block == block && b.adaptation == adaptation)
            {
                if let Some(slot) = existing.fields.iter_mut().find(|f| f.field == field) {
                    *slot = label_field;
                } else {
                    existing.fields.push(label_field);
                }
            } else {
                blocks.push(LabelBlock {
                    block,
                    adaptation,
                    fields: vec![label_field],
                });
            }
        }
        if blocks.is_empty() && redirects.is_empty() && malformed > 0 {
            return Err(Error::Protocol(format!(
                "lbl: no valid blocks or redirects ({malformed} malformed line(s) skipped)"
            )));
        }
        Ok(LblFile { blocks, redirects })
    }

    /// Measurement block by number (non-adaptation lines).
    pub fn block(&self, block: u16) -> Option<&LabelBlock> {
        self.blocks
            .iter()
            .find(|b| b.block == block && !b.adaptation)
    }

    /// Adaptation block by number (`A`-prefixed lines).
    pub fn adaptation(&self, block: u16) -> Option<&LabelBlock> {
        self.blocks
            .iter()
            .find(|b| b.block == block && b.adaptation)
    }
}

/// Normalize a VW part number: uppercase, whitespace/dash runs become a
/// single `-`, leading/trailing dashes dropped.
pub fn normalize_part_number(raw: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() || ch == '-' || ch == '_' {
            pending_dash = !out.is_empty();
            continue;
        }
        if pending_dash {
            out.push('-');
            pending_dash = false;
        }
        out.push(ch.to_ascii_uppercase());
    }
    out
}

/// Trailing part-number suffix (last dash group) when the number has at
/// least four groups (e.g. `038-906-019-BH` → `BH`).
fn part_suffix(pn: &str) -> Option<&str> {
    if pn.matches('-').count() >= 3 {
        pn.rsplit_once('-')
            .map(|(_, suffix)| suffix)
            .filter(|s| !s.is_empty())
    } else {
        None
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(star_pos) = star {
            pi = star_pos + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Match one `REDIRECT` pattern against a part number.
pub fn pattern_matches(pattern: &str, part_number: &str) -> bool {
    let pat = normalize_part_number(pattern);
    let pn = normalize_part_number(part_number);
    if pat.is_empty() || pn.is_empty() {
        return false;
    }
    if pat.contains('?') || pat.contains('*') {
        wildcard_match(&pat, &pn)
    } else if !pat.contains('-') {
        pn == pat || pn.ends_with(&format!("-{pat}"))
    } else {
        pat == pn
    }
}

/// Result of resolving a part number to a label file.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedLabel {
    /// Final file name loaded from the directory.
    pub file: String,
    /// Files visited in order (start … final).
    pub chain: Vec<String>,
    pub label: LblFile,
    /// True when at least one REDIRECT was followed.
    pub redirected: bool,
    /// Part-number suffix used for matching, if any.
    pub suffix: Option<String>,
}

/// Resolve a part number in a directory of `.lbl` files, following
/// `REDIRECT` chains (case-insensitive file names, max 10 hops, cycles
/// and missing redirect targets are errors).
pub fn resolve_in_dir(
    dir: &str,
    part_number: &str,
    address: Option<&str>,
) -> Result<ResolvedLabel> {
    let pn = normalize_part_number(part_number);
    if pn.is_empty() {
        return Err(Error::Protocol("empty part number".into()));
    }
    let suffix = part_suffix(&pn).map(|s| s.to_string());
    let mut files: Vec<(String, String)> = Vec::new();
    for entry in
        std::fs::read_dir(dir).map_err(|e| Error::Io(format!("read_dir {dir}: {e}")))?
    {
        let entry = entry.map_err(|e| Error::Io(format!("read_dir {dir}: {e}")))?;
        let path = entry.path();
        if path.is_file() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                files.push((name.to_ascii_uppercase(), name.to_string()));
            }
        }
    }
    let find = |wanted: &str| -> Option<String> {
        let up = wanted.trim().to_ascii_uppercase();
        files
            .iter()
            .find(|(upper, _)| *upper == up)
            .map(|(_, name)| name.clone())
    };
    // 1) exact specific file, 2) generic (suffix stripped), 3) XX-AA.LBL.
    let mut start = find(&format!("{pn}.LBL"));
    if start.is_none() {
        let generic = if suffix.is_some() {
            pn.rsplit_once('-')
                .map(|(head, _)| head.to_string())
                .unwrap_or_else(|| pn.clone())
        } else {
            pn.clone()
        };
        start = find(&format!("{generic}.LBL"));
    }
    if start.is_none() {
        if let Some(addr) = address {
            let prefix: String = pn
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(2)
                .collect();
            if prefix.len() == 2 && !addr.trim().is_empty() {
                start = find(&format!("{prefix}-{}.LBL", addr.trim()));
            }
        }
    }
    let Some(mut current) = start else {
        return Err(Error::Protocol(format!(
            "no VCDS label file for part number '{part_number}' in {dir}"
        )));
    };
    let mut chain = vec![current.clone()];
    let mut redirected = false;
    for _ in 0..10 {
        let bytes = std::fs::read(std::path::Path::new(dir).join(&current))
            .map_err(|e| Error::Io(format!("read {dir}/{current}: {e}")))?;
        // Real VCDS label files may be CP1252/Latin-1 (e.g. 0xB0 degree sign);
        // decode lossily instead of rejecting the whole file.
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let label = LblFile::parse(&text)
            .map_err(|e| Error::Protocol(format!("{current}: {e}")))?;
        let matched = label.redirects.iter().find(|r| {
            r.patterns
                .iter()
                .any(|p| pattern_matches(p, &pn))
        });
        let Some(redirect) = matched else {
            return Ok(ResolvedLabel {
                file: current,
                chain,
                label,
                redirected,
                suffix,
            });
        };
        let Some(next) = find(&redirect.target) else {
            return Err(Error::Protocol(format!(
                "REDIRECT target '{}' not found in {dir}",
                redirect.target
            )));
        };
        if chain.iter().any(|c| c.eq_ignore_ascii_case(&next)) {
            return Err(Error::Protocol(format!(
                "REDIRECT cycle: '{current}' -> '{next}'"
            )));
        }
        chain.push(next.clone());
        current = next;
        redirected = true;
    }
    Err(Error::Protocol(format!(
        "REDIRECT chain too deep for part number '{part_number}'"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff};\n; VCDS Label File\n;\n;-------------------------\n\n001,0,General\n001,1,Engine Speed,(G28),Range: 0...6800 RPM\n001,2,Coolant Temperature,(G62),Range: -48...+143.0 C\n002,0,Idle\n002,1,Idle Speed,,Specification: 780 RPM\n\nA001,0,Adaptation\nA001,1,Channel 1 value\n\nREDIRECT,038-906-019-100.LBL,AF,AG,BL; ATD engine\nREDIRECT,038-906-019-130.LBL,BH,BP ; ASZ engine\nREDIRECT,1J0-919-xxx.LBL,1J0-919-???-?\n";

    #[test]
    fn parses_blocks_fields_and_redirects() {
        let lbl = LblFile::parse(SAMPLE).unwrap();
        assert_eq!(lbl.blocks.len(), 3);
        let b1 = lbl.block(1).unwrap();
        assert!(!b1.adaptation);
        assert_eq!(b1.title(), Some("General"));
        assert_eq!(b1.text(1), Some("Engine Speed"));
        let f1 = b1.field(1).unwrap();
        assert_eq!(f1.extra, vec!["(G28)".to_string(), "Range: 0...6800 RPM".to_string()]);
        assert_eq!(b1.text(2), Some("Coolant Temperature"));
        assert_eq!(b1.text(4), None);
        assert!(b1.summary().contains("General"));
        let a1 = lbl.adaptation(1).unwrap();
        assert!(a1.adaptation);
        assert_eq!(a1.text(1), Some("Channel 1 value"));
        assert!(lbl.block(1).unwrap().adaptation == false);

        assert_eq!(lbl.redirects.len(), 3);
        assert_eq!(lbl.redirects[0].target, "038-906-019-100.LBL");
        assert_eq!(
            lbl.redirects[0].patterns,
            vec!["AF".to_string(), "AG".to_string(), "BL".to_string()]
        );
        assert_eq!(lbl.redirects[2].target, "1J0-919-xxx.LBL");
        assert_eq!(lbl.redirects[2].patterns, vec!["1J0-919-???-?".to_string()]);
    }

    #[test]
    fn parse_rejects_malformed_lines() {
        assert!(LblFile::parse("001,x,oops\n").is_err());
        assert!(LblFile::parse("001,1\n").is_err());
        assert!(LblFile::parse("A01,xx,oops\n").is_err());
        assert!(LblFile::parse("REDIRECT\n").is_err());
        assert!(LblFile::parse("REDIRECT,only-target.LBL\n").is_err());

        // Harmless directive-ish lines without a numeric prefix are ignored.
        let lbl = LblFile::parse("Some header text\n\n; comment\n").unwrap();
        assert!(lbl.blocks.is_empty());
        assert!(lbl.redirects.is_empty());
    }

    #[test]
    fn tolerates_malformed_block_lines_in_real_world_files() {
        // Representative malformed lines from the 24 rejected VAGDroid `.lbl`
        // files; all are skipped while the surrounding valid blocks parse.
        let text = "\
; legacy label dump
001,0,General
001,1,Engine Speed
116,,Control Status
2
24,Vacant
81,4
110.2.coolant temp
15,0 Alarm source
A017,7
081,0*End of documented measuring blocks for this module.
104,Start Adaptation Value
126,2---
45,Undocumented
255\t= GPS-antenna not connected
211.4,,Act. boost?
142,2
4,
002,0,Second Block
002,1,Coolant Temperature
";
        let lbl = LblFile::parse(text).unwrap();
        assert_eq!(lbl.blocks.len(), 2);
        assert_eq!(lbl.block(1).unwrap().title(), Some("General"));
        assert_eq!(lbl.block(1).unwrap().text(1), Some("Engine Speed"));
        assert_eq!(lbl.block(2).unwrap().title(), Some("Second Block"));
        assert_eq!(lbl.block(2).unwrap().text(1), Some("Coolant Temperature"));
        assert!(lbl.redirects.is_empty());

        // A file with only malformed block lines is still rejected.
        assert!(LblFile::parse("116,,Control Status\n").is_err());
        assert!(LblFile::parse("24,Vacant\n").is_err());
        assert!(LblFile::parse("81,4\n").is_err());
        // Malformed REDIRECT lines remain hard errors even next to valid blocks.
        assert!(LblFile::parse("001,0,Ok\nREDIRECT,only-target.LBL\n").is_err());
    }

    #[test]
    fn normalizes_part_numbers_and_matches_patterns() {
        assert_eq!(normalize_part_number(" 1j0 919 837 b "), "1J0-919-837-B");
        assert_eq!(normalize_part_number("038-906-019-bh"), "038-906-019-BH");
        assert_eq!(normalize_part_number("1J0  919 -- 837"), "1J0-919-837");

        // Bare suffix patterns.
        assert!(pattern_matches("BH", "038-906-019-BH"));
        assert!(pattern_matches("bh", "038-906-019-BH"));
        assert!(!pattern_matches("AF", "038-906-019-BH"));
        assert!(!pattern_matches("B", "038-906-019-BH"));
        // Wildcards: '?' exactly one char, '*' any run.
        assert!(pattern_matches("1J?-919-???-?", "1J0-919-837-B"));
        assert!(!pattern_matches("1J?-919-???-?", "1J0-919-837-BB"));
        assert!(pattern_matches("1J0-919-*", "1J0-919-837-B"));
        assert!(!pattern_matches("1J0-920-*", "1J0-919-837-B"));
        // Full part-number pattern without wildcards matches exactly.
        assert!(pattern_matches("038-906-019-BH", "038-906-019-BH"));
        assert!(!pattern_matches("038-906-019-BH", "038-906-019-BHX"));
    }

    #[test]
    fn resolve_follows_redirect_chains_and_handles_fallbacks() {
        let dir = std::env::temp_dir().join(format!("openlaunch-lbl-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| {
            std::fs::write(dir.join(name), text).unwrap();
        };
        write(
            "038-906-019.LBL",
            "001,0,Generic Base\nREDIRECT,038-906-019-mid.LBL,BH,BP ; diesel\n",
        );
        write(
            "038-906-019-mid.LBL",
            "001,0,Mid\nREDIRECT,038-906-019-130.LBL,038-906-019-BH\n",
        );
        write(
            "038-906-019-130.LBL",
            "001,0,ASZ 130HP\n001,1,Engine Speed,(G28)\n",
        );
        write("038-906-019-AF.LBL", "001,0,Specific AF\n");
        // Address-based fallback file with a wildcard redirect.
        write(
            "1J-17.LBL",
            "001,0,Cluster generic\nREDIRECT,1J-17-cluster.LBL,1J0-919-837-?\n",
        );
        write("1J-17-cluster.LBL", "001,0,Cluster matched\n");
        // Cycle and missing-target cases.
        write(
            "111-222-333-AA.LBL",
            "REDIRECT,111-222-333-AB.LBL,111-222-333-AA\n",
        );
        write(
            "111-222-333-AB.LBL",
            "REDIRECT,111-222-333-AA.LBL,111-222-333-AA\n",
        );
        write(
            "222-222-222-AA.LBL",
            "REDIRECT,missing-target.LBL,222-222-222-AA\n",
        );

        let d = dir.to_string_lossy().to_string();

        // Multi-hop chain generic → mid → 130.
        let r = resolve_in_dir(&d, "038 906 019 BH", None).unwrap();
        assert_eq!(r.suffix.as_deref(), Some("BH"));
        assert!(r.redirected);
        assert_eq!(
            r.chain,
            vec![
                "038-906-019.LBL".to_string(),
                "038-906-019-mid.LBL".to_string(),
                "038-906-019-130.LBL".to_string()
            ]
        );
        assert_eq!(r.file, "038-906-019-130.LBL");
        assert_eq!(r.label.block(1).unwrap().title(), Some("ASZ 130HP"));
        assert_eq!(r.label.block(1).unwrap().text(1), Some("Engine Speed"));

        // Specific file wins (case-insensitive part number).
        let r = resolve_in_dir(&d, "038 906 019 af", None).unwrap();
        assert!(!r.redirected);
        assert_eq!(r.file, "038-906-019-AF.LBL");
        assert_eq!(r.label.block(1).unwrap().title(), Some("Specific AF"));

        // No suffix match → generic file's own blocks remain.
        let r = resolve_in_dir(&d, "038 906 019 ZZ", None).unwrap();
        assert!(!r.redirected);
        assert_eq!(r.file, "038-906-019.LBL");
        assert_eq!(r.label.block(1).unwrap().title(), Some("Generic Base"));

        // No direct/generic file: XX-AA.LBL fallback by address + wildcard.
        let r = resolve_in_dir(&d, "1J0 919 837 B", Some("17")).unwrap();
        assert!(r.redirected);
        assert_eq!(r.file, "1J-17-cluster.LBL");
        assert_eq!(r.label.block(1).unwrap().title(), Some("Cluster matched"));

        // REDIRECT cycles and missing targets are errors; unknown PN too.
        assert!(resolve_in_dir(&d, "111 222 333 AA", None).is_err());
        assert!(resolve_in_dir(&d, "222 222 222 AA", None).is_err());
        assert!(resolve_in_dir(&d, "999 999 999 ZZ", None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_reads_cp1252_labels_lossily() {
        let dir = std::env::temp_dir().join(format!("openlaunch-lbl-cp1252-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 0xB0 is the CP1252/Latin-1 degree sign, invalid UTF-8.
        let bytes = b"001,0,Coolant 80\xb0C\n001,1,Temp \xb0C,(G62)\n";
        std::fs::write(dir.join("000-000-001-AA.LBL"), bytes).unwrap();
        let d = dir.to_string_lossy().to_string();
        let resolved = resolve_in_dir(&d, "000 000 001 AA", None).unwrap();
        assert_eq!(resolved.file, "000-000-001-AA.LBL");
        let title = resolved.label.block(1).unwrap().title().unwrap().to_string();
        assert!(title.contains("Coolant") && title.contains("80"), "{title}");
        let field = resolved.label.block(1).unwrap().text(1).unwrap().to_string();
        assert!(field.contains("Temp"), "{field}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
