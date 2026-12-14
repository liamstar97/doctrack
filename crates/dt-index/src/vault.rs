use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use tracing::warn;
use walkdir::WalkDir;

/// Where a file reference came from — determines trust level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileRefSource {
    /// From frontmatter file-registry — high trust, explicit path
    Frontmatter,
    /// From a markdown file-registry table (the `_project.md` convention) — high trust
    RegistryTable,
    /// From backtick content in note body — needs validation
    InlineCode,
}

/// A reference to a code file found in a vault note.
#[derive(Debug, Clone)]
pub struct FileRef {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub source: FileRefSource,
    /// True if this is a bare filename (e.g. "Foo.java") rather than a path with directories
    pub is_bare_filename: bool,
    /// True for an inline path that only ever appears as the second half of
    /// a pair (`` `name` `path` ``). It names the file the paired symbol is
    /// in, so it links that one symbol, not every symbol in the file.
    pub paired_only: bool,
}

/// Parsed representation of a single vault note.
#[derive(Debug, Clone)]
pub struct VaultNote {
    pub path: PathBuf,
    pub title: String,
    pub note_type: String,
    pub frontmatter: Frontmatter,
    pub file_refs: Vec<FileRef>,
    /// Every wikilink target in the note: body links plus links held in
    /// frontmatter properties (e.g. `feature: "[[features/auth]]"`).
    pub wikilinks: Vec<String>,
    /// The subset of `wikilinks` that came from frontmatter, as
    /// `(property key, target)`. Obsidian counts these as real links (graph,
    /// backlinks, Bases), so doctrack does too.
    pub property_links: Vec<(String, String)>,
    /// Code identifiers found in inline backticks, deduplicated. Precomputed at
    /// parse time so linking is a map lookup rather than a scan of the note body.
    pub code_idents: Vec<String>,
    /// Every code reference with its position, from [`crate::refs::scan`].
    pub refs: Vec<crate::refs::NoteRef>,
    pub summary: String,
    pub body: String,
    /// 1-based file lines (frontmatter included) that hold a git conflict
    /// marker outside fenced code. See [`conflict_marker_lines`].
    pub conflict_markers: Vec<usize>,
    /// Conflict blocks the merge driver left in the note, still open. See
    /// [`crate::conflict`].
    pub conflict_blocks: Vec<crate::conflict::ConflictBlock>,
}

/// YAML frontmatter from a doctrack note.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Frontmatter {
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub note_type: Option<String>,
    pub tags: Vec<String>,
    #[serde(rename = "file-registry")]
    pub file_registry: Vec<String>,
    pub files: Vec<String>,
    pub components: Vec<String>,
    pub related: Vec<String>,
    pub last_updated: Option<String>,
    pub status: Option<String>,
    /// Obsidian's built-in `aliases` property: other names for the note that
    /// show up in link suggestions and search.
    #[serde(deserialize_with = "string_or_seq")]
    pub aliases: Vec<String>,
    /// One-line description of the note, shown in Bases views and used as the
    /// note's summary instead of its first paragraph when present.
    pub summary: Option<String>,
    /// `generated: true` marks a note that a script or tool writes, such as a
    /// file registry or an endpoint inventory. Validate skips its prose checks
    /// and warns when its body no longer matches `generated_hash`.
    #[serde(deserialize_with = "bool_like")]
    pub generated: bool,
    /// `sha256:` and the hex digest of the body the generator wrote. See
    /// [`generated_body_hash`].
    pub generated_hash: Option<String>,
}

/// Accept `true`/`false` or the strings `"true"`/`"yes"`, so a quoted value
/// does not make the whole frontmatter unreadable.
fn bool_like<'de, D>(de: D) -> std::result::Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BoolLike {
        Bool(bool),
        Text(String),
    }
    Ok(match BoolLike::deserialize(de)? {
        BoolLike::Bool(b) => b,
        BoolLike::Text(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "yes"),
    })
}

/// The `generated_hash` value for a note body: `sha256:` and the hex SHA-256
/// of the body after the frontmatter, with `\r\n` read as `\n` and leading
/// and trailing whitespace removed. A generator can write the same value with
/// `sha256sum` over that text.
pub fn generated_body_hash(body: &str) -> String {
    use sha2::{Digest, Sha256};
    let text = body.replace("\r\n", "\n");
    let digest = Sha256::digest(text.trim().as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}

/// Accept either a single string or a list for list-like properties, so a
/// hand-written `aliases: Foo` does not make the whole frontmatter unreadable.
fn string_or_seq<'de, D>(de: D) -> std::result::Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
        Null(()),
    }
    Ok(match OneOrMany::deserialize(de)? {
        OneOrMany::One(s) => vec![s],
        OneOrMany::Many(v) => v,
        OneOrMany::Null(()) => Vec::new(),
    })
}

/// Frontmatter keys whose values are never wikilinks.
const NON_LINK_PROPERTIES: &[&str] = &["tags", "files", "file-registry", "last_updated", "date"];

/// Collect `[[...]]` targets held in frontmatter property values, as
/// `(property key, target)`. Obsidian requires such links to be quoted strings
/// (`feature: "[[features/auth]]"`); both single values and lists are read.
pub fn extract_property_links(yaml: &str) -> Vec<(String, String)> {
    let Ok(serde_yaml::Value::Mapping(map)) = serde_yaml::from_str::<serde_yaml::Value>(yaml)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, value) in &map {
        let Some(key) = key.as_str() else { continue };
        if NON_LINK_PROPERTIES.contains(&key) {
            continue;
        }
        let mut strings = Vec::new();
        collect_strings(value, &mut strings);
        for s in strings {
            for target in extract_wikilinks(s) {
                out.push((key.to_string(), target));
            }
        }
    }
    out
}

fn collect_strings<'a>(value: &'a serde_yaml::Value, out: &mut Vec<&'a str>) {
    match value {
        serde_yaml::Value::String(s) => out.push(s),
        serde_yaml::Value::Sequence(seq) => {
            for v in seq {
                collect_strings(v, out);
            }
        }
        serde_yaml::Value::Mapping(map) => {
            for (_, v) in map {
                collect_strings(v, out);
            }
        }
        _ => {}
    }
}

/// Vault subdirectories that hold Obsidian's own state or doctrack's
/// conflict ledger rather than notes.
const VAULT_SKIP_DIRS: &[&str] = &[
    ".obsidian",
    ".trash",
    ".git",
    ".smart-env",
    ".cache",
    ".conflicts",
];

/// True if this path lives inside a directory the vault walk should ignore.
pub fn is_vault_internal(path: &Path) -> bool {
    path.components()
        .any(|c| VAULT_SKIP_DIRS.contains(&c.as_os_str().to_string_lossy().as_ref()))
}

/// Parse all markdown notes in a vault directory.
pub fn parse_vault(vault_root: &Path) -> Result<Vec<VaultNote>> {
    let mut notes = Vec::new();

    for entry in WalkDir::new(vault_root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !(e.file_type().is_dir() && VAULT_SKIP_DIRS.contains(&name.as_ref()))
        })
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "md") {
            match parse_note(path) {
                Ok(note) => notes.push(note),
                Err(e) => warn!("failed to parse note {:?}: {}", path, e),
            }
        }
    }

    Ok(notes)
}

/// Parse a single vault note from a markdown file.
pub fn parse_note(path: &Path) -> Result<VaultNote> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("reading note: {}", path.display()))?;

    let (frontmatter, body) = split_frontmatter(&content);

    let fm: Frontmatter = if let Some(yaml) = frontmatter {
        serde_yaml::from_str(yaml).unwrap_or_default()
    } else {
        Frontmatter::default()
    };

    let title = fm
        .title
        .clone()
        .or_else(|| extract_h1(body))
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });

    let note_type = fm.note_type.clone().unwrap_or_default();

    // Fenced code blocks are examples and diagrams, not references. Strip them
    // once and derive every backtick-based signal from what's left, so a Mermaid
    // node label or a code sample can't manufacture links.
    let prose = strip_fenced_blocks(body);

    let refs = crate::refs::scan(&content);
    let (paired_paths, paired_names) = paired_only(&refs);
    let mut file_refs = extract_file_refs(&fm, &prose);
    for fr in &mut file_refs {
        fr.paired_only = fr.source == FileRefSource::InlineCode
            && fr.line.is_none()
            && paired_paths.contains(fr.path.to_string_lossy().as_ref());
    }
    let property_links = frontmatter.map(extract_property_links).unwrap_or_default();
    let mut wikilinks: Vec<String> = property_links.iter().map(|(_, t)| t.clone()).collect();
    wikilinks.extend(extract_wikilinks(body));
    let mut code_idents = extract_code_idents(&prose);
    code_idents.retain(|name| !paired_names.contains(name.as_str()));
    let summary = fm
        .summary
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| extract_summary(body));

    Ok(VaultNote {
        path: path.to_path_buf(),
        title,
        note_type,
        frontmatter: fm,
        file_refs,
        wikilinks,
        property_links,
        code_idents,
        refs,
        summary,
        body: body.to_string(),
        conflict_markers: conflict_marker_lines(&content),
        conflict_blocks: crate::conflict::parse_conflict_blocks(&content),
    })
}

/// Paths and bare names that appear only inside pairs. Those link through
/// the pair alone: a paired name must not also link every definition of that
/// name, and a paired path must not link every symbol in its file.
fn paired_only(
    refs: &[crate::refs::NoteRef],
) -> (
    std::collections::HashSet<String>,
    std::collections::HashSet<String>,
) {
    use crate::refs::{RefSource, RefTarget};
    use std::collections::HashSet;
    let mut paired_paths = HashSet::new();
    let mut loose_paths = HashSet::new();
    let mut paired_names = HashSet::new();
    let mut loose_names = HashSet::new();
    for r in refs {
        match &r.target {
            RefTarget::File { path, paired, .. } if r.source == RefSource::Inline => {
                if *paired {
                    paired_paths.insert(path.clone());
                } else {
                    loose_paths.insert(path.clone());
                }
            }
            RefTarget::Symbol {
                name, parent, file, ..
            } => {
                if file.is_some() && parent.is_none() {
                    paired_names.insert(name.clone());
                } else if parent.is_none() {
                    loose_names.insert(name.clone());
                }
            }
            _ => {}
        }
    }
    (&paired_paths - &loose_paths, &paired_names - &loose_names)
}

/// Split frontmatter from body. Returns (Some(yaml), body) or (None, full_content).
fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    if !content.starts_with("---") {
        return (None, content);
    }

    if let Some(end) = content[3..].find("\n---") {
        let yaml = &content[3..3 + end];
        let body = &content[3 + end + 4..];
        (Some(yaml.trim()), body)
    } else {
        (None, content)
    }
}

/// Extract the first H1 heading from markdown body.
fn extract_h1(body: &str) -> Option<String> {
    for line in body.lines() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            return Some(heading.to_string());
        }
    }
    None
}

/// Extract file references from frontmatter, markdown registry tables, and
/// inline code paths. Deduplicated on (path, line), keeping the highest-trust
/// source — a file listed in frontmatter *and* mentioned in prose is one
/// reference, not two.
fn extract_file_refs(fm: &Frontmatter, prose: &str) -> Vec<FileRef> {
    let mut refs: Vec<FileRef> = Vec::new();

    let push = |raw: &str, source: FileRefSource, refs: &mut Vec<FileRef>| {
        let Some((path, line)) = parse_file_ref(raw) else {
            return;
        };
        if refs.iter().any(|r| r.path == path && r.line == line) {
            return;
        }
        let is_bare = !path.to_string_lossy().contains('/');
        refs.push(FileRef {
            path,
            line,
            source,
            is_bare_filename: is_bare,
            paired_only: false,
        });
    };

    // From frontmatter file-registry and files — trusted, always include
    for entry in fm.file_registry.iter().chain(fm.files.iter()) {
        push(entry, FileRefSource::Frontmatter, &mut refs);
    }

    // From markdown registry tables — `_project.md` keeps its file registry as a
    // table rather than frontmatter, so without this the registry is invisible.
    for entry in find_table_paths(prose) {
        push(&entry, FileRefSource::RegistryTable, &mut refs);
    }

    // From inline backtick code — filtered more carefully
    for cap in find_backtick_paths(prose) {
        push(&cap, FileRefSource::InlineCode, &mut refs);
    }

    refs
}

/// Collect first-column cells of markdown tables that look like file paths.
///
/// This is how the `_project.md` File Registry is expressed:
///
/// ```text
/// | Source File                  | Feature | Component  |
/// |------------------------------|---------|------------|
/// | src/auth/SessionManager.java | auth    | session    |
/// ```
fn find_table_paths(body: &str) -> Vec<String> {
    let mut paths = Vec::new();

    for line in body.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        // Skip the header separator row (|---|---|)
        if trimmed.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
            continue;
        }
        let Some(first_cell) = trimmed
            .trim_start_matches('|')
            .split('|')
            .next()
            .map(|c| c.trim().trim_matches('`').trim())
        else {
            continue;
        };
        if looks_like_path(first_cell) {
            paths.push(first_cell.to_string());
        }
    }

    paths
}

/// Extract deduplicated code identifiers from inline backtick spans.
fn extract_code_idents(prose: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut idents = Vec::new();

    for content in backtick_spans(prose) {
        if looks_like_identifier(&content) && seen.insert(content.clone()) {
            idents.push(content);
        }
    }

    idents
}

/// Heuristic: does this look like a code identifier rather than a file path or prose?
pub fn looks_like_identifier(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.contains(' ') || s.contains('/') {
        return false;
    }
    // Must start with a letter or underscore
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parse a file reference like "src/auth.rs:42" into (path, optional line).
fn parse_file_ref(s: &str) -> Option<(PathBuf, Option<u32>)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }

    // Check for path:line format
    if let Some((path_str, line_str)) = s.rsplit_once(':')
        && let Ok(line) = line_str.parse::<u32>()
    {
        return Some((PathBuf::from(path_str), Some(line)));
    }

    Some((PathBuf::from(s), None))
}

/// Collect the contents of every inline backtick span in the text.
///
/// Spans are matched within a single line: an unclosed backtick shouldn't
/// swallow the rest of the document.
fn backtick_spans(body: &str) -> Vec<String> {
    let mut spans = Vec::new();

    for line in body.lines() {
        let mut rest = line;
        while let Some(start) = rest.find('`') {
            rest = &rest[start + 1..];
            let Some(end) = rest.find('`') else { break };
            let content = rest[..end].trim();
            if !content.is_empty() {
                spans.push(content.to_string());
            }
            rest = &rest[end + 1..];
        }
    }

    spans
}

/// Find backtick-enclosed strings that look like file paths.
fn find_backtick_paths(body: &str) -> Vec<String> {
    backtick_spans(body)
        .into_iter()
        .filter(|s| {
            // `src/auth.rs:42` is a path with a line.
            let path = match s.rsplit_once(':') {
                Some((p, n)) if n.parse::<u32>().is_ok() => p,
                _ => s.as_str(),
            };
            looks_like_path(path)
        })
        .collect()
}

/// Known code file extensions.
const CODE_EXTENSIONS: &[&str] = &[
    ".rs", ".ts", ".tsx", ".js", ".jsx", ".py", ".go", ".java", ".c", ".cpp", ".cc", ".cxx", ".h",
    ".hpp", ".kt", ".swift", ".rb", ".cs", ".scala",
];

/// Heuristic: does this backtick content look like a file path?
pub fn looks_like_path(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.contains(' ') {
        return false;
    }

    // Reject URLs
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("ftp://") {
        return false;
    }

    // Reject API routes / endpoints (start with / but no file extension)
    if s.starts_with('/') && !CODE_EXTENSIONS.iter().any(|ext| s.ends_with(ext)) {
        return false;
    }

    // Reject things that look like config keys, env vars, or CLI flags
    if s.starts_with("--") || s.starts_with('$') || s.contains('=') {
        return false;
    }

    // Reject package/class notation (e.g. com.example.Foo) unless it also has a file extension
    if s.contains('.') && !s.contains('/') {
        let has_code_ext = CODE_EXTENSIONS.iter().any(|ext| s.ends_with(ext));
        if !has_code_ext {
            return false;
        }
    }

    // Accept: has a slash with a code extension, or is a bare filename with a code extension
    if s.contains('/') {
        // Has path separators — likely a real path
        return CODE_EXTENSIONS.iter().any(|ext| s.ends_with(ext))
            || s.ends_with(".json")
            || s.ends_with(".yaml")
            || s.ends_with(".yml")
            || s.ends_with(".toml")
            || s.ends_with(".xml")
            || s.ends_with(".properties");
    }

    // Bare filename with a code extension
    CODE_EXTENSIONS.iter().any(|ext| s.ends_with(ext))
}

/// Normalize an Obsidian wikilink target by stripping `|alias`, `#heading`/`#^block`,
/// leading `./` or `/`, and an explicit `.md` extension.
///
/// Inside a Markdown table the alias pipe is written `\|` (`[[a\|b]]`), because a
/// bare `|` ends the cell. The backslash before the pipe is part of that escape,
/// not of the target.
pub fn normalize_wikilink_target(raw: &str) -> &str {
    let without_alias = match raw.find('|') {
        Some(i) => raw[..i].strip_suffix('\\').unwrap_or(&raw[..i]),
        None => raw,
    };
    let without_anchor = without_alias.split('#').next().unwrap_or(without_alias);
    let trimmed = without_anchor
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/');
    trimmed
        .strip_suffix(".md")
        .or_else(|| trimmed.strip_suffix(".MD"))
        .unwrap_or(trimmed)
        .trim()
}

/// Byte offsets of the alias pipes in one table row that are not escaped.
///
/// A `|` inside `[[target|alias]]` ends the table cell in Obsidian and GitHub,
/// so the cell holds `[[target` and the next cell holds `alias]]`, and the
/// link breaks. Obsidian's fix is `[[target\|alias]]`. Inline code spans are
/// skipped. A line that is not a table row (it must start with `|`) has none.
fn unescaped_link_pipes_in_row(line: &str) -> Vec<usize> {
    let mut out = Vec::new();
    if !line.trim_start().starts_with('|') {
        return out;
    }
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            // Skip an inline code span: a run of N backticks up to the next run of N.
            let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            let fence = &line[i..i + run];
            match line[i + run..].find(fence) {
                Some(end) => i += run + end + run,
                None => i += run,
            }
            continue;
        }
        if bytes[i] == b'[' && bytes.get(i + 1) == Some(&b'[') {
            let start = i + 2;
            let Some(end) = line[start..].find("]]") else {
                break;
            };
            for (j, b) in line[start..start + end].bytes().enumerate() {
                let at = start + j;
                if b == b'|' && (at == 0 || bytes[at - 1] != b'\\') {
                    out.push(at);
                }
            }
            i = start + end + 2;
            continue;
        }
        i += 1;
    }
    out
}

/// Walk the lines of a note outside fenced code blocks, giving each line
/// (without its line ending), its ending, and its 1-based line number.
pub(crate) fn for_each_unfenced_line(content: &str, mut f: impl FnMut(&str, &str, usize, bool)) {
    let mut in_fence = false;
    for (n, segment) in content.split_inclusive('\n').enumerate() {
        let (line, nl) = if let Some(s) = segment.strip_suffix("\r\n") {
            (s, "\r\n")
        } else if let Some(s) = segment.strip_suffix('\n') {
            (s, "\n")
        } else {
            (segment, "")
        };
        let t = line.trim_start();
        let fence_line = t.starts_with("```") || t.starts_with("~~~");
        if fence_line {
            in_fence = !in_fence;
        }
        f(line, nl, n + 1, in_fence || fence_line);
    }
}

/// Lines that hold a git conflict marker, 1-based over the whole file,
/// frontmatter included.
///
/// `<<<<<<<`, `|||||||` and `>>>>>>>` count wherever they start a line,
/// followed by a space or the end of the line. `=======` counts only between
/// an opening `<<<<<<<` and its closing `>>>>>>>`, because on its own it is a
/// Markdown heading underline. Lines inside fenced code are skipped, so a note
/// can show what a conflict looks like.
pub fn conflict_marker_lines(content: &str) -> Vec<usize> {
    fn is_marker(line: &str, ch: char) -> bool {
        let rest = line.trim_end_matches(['\r', '\n']);
        let run = rest.chars().take_while(|&c| c == ch).count();
        run == 7
            && rest[7..]
                .chars()
                .next()
                .is_none_or(|c| c == ' ' || c == '\t')
    }
    let mut found = Vec::new();
    let mut open = false;
    for_each_unfenced_line(content, |line, _, n, fenced| {
        if fenced {
            return;
        }
        if is_marker(line, '<') {
            open = true;
            found.push(n);
        } else if is_marker(line, '>') {
            open = false;
            found.push(n);
        } else if is_marker(line, '|') || (open && line.trim_end() == "=======") {
            found.push(n);
        }
    });
    found
}

/// Table-row wikilinks whose alias pipe is not escaped, as `(line, link)`.
/// See [`escape_table_link_pipes`] for the fix.
pub fn unescaped_table_links(content: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for_each_unfenced_line(content, |line, _, n, fenced| {
        if fenced {
            return;
        }
        for at in unescaped_link_pipes_in_row(line) {
            let start = line[..at].rfind("[[").unwrap_or(at);
            let end = line[at..].find("]]").map_or(line.len(), |e| at + e + 2);
            found.push((n, line[start..end].to_string()));
        }
    });
    found
}

/// Escape the alias pipe of every wikilink in a table row (`[[a|b]]` becomes
/// `[[a\|b]]`), outside fenced blocks and inline code. Returns the new content
/// and how many pipes were escaped. Running it twice changes nothing.
pub fn escape_table_link_pipes(content: &str) -> (String, usize) {
    let mut out = String::with_capacity(content.len());
    let mut count = 0;
    for_each_unfenced_line(content, |line, nl, _, fenced| {
        let pipes = if fenced {
            Vec::new()
        } else {
            unescaped_link_pipes_in_row(line)
        };
        // A formatter that read the pipe as a cell break may have padded the
        // two halves with spaces (`[[a    |    b]]`); drop that padding too.
        let mut last = 0;
        for &at in &pipes {
            let before = line[last..at].trim_end_matches([' ', '\t']);
            let after = at
                + 1
                + (line[at + 1..].len() - line[at + 1..].trim_start_matches([' ', '\t']).len());
            out.push_str(before);
            out.push_str("\\|");
            last = after;
        }
        out.push_str(&line[last..]);
        out.push_str(nl);
        count += pipes.len();
    });
    (out, count)
}

/// Extract [[wikilinks]] from markdown body, skipping code blocks and inline code.
pub fn extract_wikilinks(body: &str) -> Vec<String> {
    // First, strip fenced code blocks and inline code to avoid false positives
    let stripped = strip_code_spans(body);

    let mut links = Vec::new();
    let mut rest = stripped.as_str();

    while let Some(start) = rest.find("[[") {
        rest = &rest[start + 2..];
        if let Some(end) = rest.find("]]") {
            let link = &rest[..end];
            // Strip |alias, #heading/#^block, and .md suffix; skip pure same-note anchors
            let target = normalize_wikilink_target(link);
            // Reject things that look like variable interpolation or code
            if !target.is_empty() && !target.starts_with('$') && !target.contains('(') {
                links.push(target.to_string());
            }
            rest = &rest[end + 2..];
        } else {
            break;
        }
    }

    links
}

/// Blank out fenced code blocks, preserving line structure.
///
/// Inline backticks are left intact — they carry the file paths and symbol
/// names we want. Only fenced blocks (code samples, Mermaid diagrams) are
/// dropped, because their contents are illustrative rather than referential.
pub fn strip_fenced_blocks(body: &str) -> String {
    let mut result = String::with_capacity(body.len());
    let mut in_fenced_block = false;

    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            in_fenced_block = !in_fenced_block;
            result.push('\n');
            continue;
        }
        if !in_fenced_block {
            result.push_str(line);
        }
        result.push('\n');
    }

    result
}

/// True if a note's file reference denotes `path`.
///
/// A reference matches when its path components are a suffix of the target's:
/// `auth/session.rs` matches `src/auth/session.rs`, and `session.rs` matches it
/// too. Plain string `ends_with` would additionally match `src/auth/mysession.rs`,
/// which is how unrelated notes ended up attached to a file.
pub fn ref_matches_path(reference: &Path, path: &Path) -> bool {
    let target: Vec<_> = path.components().collect();
    let refc: Vec<_> = reference.components().collect();

    if refc.is_empty() || refc.len() > target.len() {
        return false;
    }
    target[target.len() - refc.len()..] == refc[..]
}

/// True if `haystack` mentions `ident` as a standalone identifier.
///
/// A plain substring test reports `new` as "documented" by any note containing
/// the word "renewal", and `Index` by any note containing "index" — so symbol
/// drift detection needs identifier boundaries, not `contains`.
pub fn mentions_identifier(haystack: &str, ident: &str) -> bool {
    if ident.is_empty() {
        return false;
    }
    let hay = haystack.to_ascii_lowercase();
    let needle = ident.to_ascii_lowercase();
    let bytes = hay.as_bytes();

    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';

    let mut from = 0;
    while let Some(offset) = hay[from..].find(&needle) {
        let start = from + offset;
        let end = start + needle.len();
        let before_ok = start == 0 || !is_word(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_word(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        from = start + 1;
    }

    false
}

/// Replace fenced code blocks and inline backtick spans with empty strings.
fn strip_code_spans(body: &str) -> String {
    let mut result = String::with_capacity(body.len());
    let mut in_fenced_block = false;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fenced_block = !in_fenced_block;
            result.push('\n');
            continue;
        }
        if in_fenced_block {
            result.push('\n');
            continue;
        }
        // Strip inline backtick spans
        let mut in_backtick = false;
        for ch in line.chars() {
            if ch == '`' {
                in_backtick = !in_backtick;
            } else if !in_backtick {
                result.push(ch);
            }
        }
        result.push('\n');
    }

    result
}

/// Extract first meaningful paragraph as summary.
fn extract_summary(body: &str) -> String {
    let mut lines = Vec::new();

    for line in body.lines() {
        let trimmed = line.trim();
        // Skip headings, empty lines, and frontmatter artifacts
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("---") {
            if !lines.is_empty() {
                break; // End of first paragraph
            }
            continue;
        }
        lines.push(trimmed);
    }

    let summary = lines.join(" ");
    if summary.chars().count() > 300 {
        let truncated: String = summary.chars().take(297).collect();
        format!("{truncated}...")
    } else {
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_table_alias_resolves_to_its_target() {
        assert_eq!(
            normalize_wikilink_target("features/auth\\|Auth"),
            "features/auth"
        );
        assert_eq!(
            normalize_wikilink_target("features/auth|Auth"),
            "features/auth"
        );
        let links = extract_wikilinks("| x | [[features/auth\\|Auth]] |\n");
        assert_eq!(links, vec!["features/auth"]);
    }

    #[test]
    fn finds_unescaped_pipes_in_table_rows_only() {
        let body = "\nProse [[a|A]] is fine.\n\n| Note | Why |\n|---|---|\n| [[a|A]] | one |\n| [[b\\|B]] | escaped |\n| `[[c|C]]` | code |\n\n```\n| [[d|D]] | fenced |\n```\n";
        let found = unescaped_table_links(body);
        assert_eq!(found, vec![(6, "[[a|A]]".to_string())]);
    }

    #[test]
    fn escaping_table_links_is_idempotent_and_drops_padding() {
        let body = "| [[a|A]] — x |\n| [[features/b      | b]]      | y |\nProse [[c|C]].\n";
        let (once, n) = escape_table_link_pipes(body);
        assert_eq!(n, 2);
        assert_eq!(
            once,
            "| [[a\\|A]] — x |\n| [[features/b\\|b]]      | y |\nProse [[c|C]].\n"
        );
        let (twice, m) = escape_table_link_pipes(&once);
        assert_eq!(m, 0);
        assert_eq!(once, twice);
        assert!(unescaped_table_links(&once).is_empty());
    }

    #[test]
    fn generated_hash_ignores_line_endings_and_outer_whitespace() {
        let a = generated_body_hash("\n# T\nbody\n");
        assert_eq!(a, generated_body_hash("\r\n# T\r\nbody\r\n\r\n"));
        assert_ne!(a, generated_body_hash("\n# T\nbody edited\n"));
        assert!(a.starts_with("sha256:") && a.len() == 7 + 64);
    }

    #[test]
    fn conflict_markers_found_in_frontmatter_and_body() {
        let note = "---\ntitle: A\n<<<<<<< ours\nsummary: one\n=======\nsummary: two\n>>>>>>> theirs\n---\n# A\n";
        assert_eq!(conflict_marker_lines(note), vec![3, 5, 7]);
        let body = "# A\n\n<<<<<<< HEAD\nmine\n||||||| base\nold\n=======\nyours\n>>>>>>> branch\n";
        assert_eq!(conflict_marker_lines(body), vec![3, 5, 7, 9]);
    }

    #[test]
    fn conflict_markers_ignore_fences_and_headings() {
        // A setext heading underline is not a marker without an open block.
        assert!(conflict_marker_lines("Title\n=======\n\nText\n").is_empty());
        // Marker-like lines inside fenced code are examples.
        let fenced = "# Git\n\n```text\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> other\n```\n";
        assert!(conflict_marker_lines(fenced).is_empty());
        let tilde = "~~~\n<<<<<<< HEAD\n~~~\n";
        assert!(conflict_marker_lines(tilde).is_empty());
        // Longer or shorter runs, or text glued on, are not markers.
        assert!(conflict_marker_lines("<<<<<<<< x\n<<<<<< x\n<<<<<<<x\n").is_empty());
        // Indented lines are not markers (git writes them at column 0).
        assert!(conflict_marker_lines("  <<<<<<< HEAD\n").is_empty());
        // CRLF endings still match.
        assert_eq!(
            conflict_marker_lines("<<<<<<< HEAD\r\n=======\r\n>>>>>>> b\r\n"),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn test_split_frontmatter() {
        let content = "---\ntitle: Test\ntype: feature\n---\n# Body\nContent here.";
        let (fm, body) = split_frontmatter(content);
        assert!(fm.is_some());
        assert!(body.contains("Body"));
    }

    #[test]
    fn test_extract_wikilinks() {
        let body = "See [[Auth Flow]] and [[Session Manager|sessions]] for details.";
        let links = extract_wikilinks(body);
        assert_eq!(links, vec!["Auth Flow", "Session Manager"]);
    }

    #[test]
    fn test_extract_wikilinks_skips_code() {
        // Wikilinks inside inline code should be ignored
        let body = "See [[Real Link]] and `some code with [[fake link]]` here.";
        let links = extract_wikilinks(body);
        assert_eq!(links, vec!["Real Link"]);
    }

    #[test]
    fn test_extract_wikilinks_skips_fenced_blocks() {
        let body = "See [[Real Link]].\n\n```java\nmap.get([[key]]);\n```\n\nAnd [[Another Link]].";
        let links = extract_wikilinks(body);
        assert_eq!(links, vec!["Real Link", "Another Link"]);
    }

    #[test]
    fn test_extract_wikilinks_skips_variables() {
        // $variable syntax should not be treated as wikilinks
        let body = "Uses [[$varName]] and [[Real Note]].";
        let links = extract_wikilinks(body);
        assert_eq!(links, vec!["Real Note"]);
    }

    #[test]
    fn test_extract_summary_truncates_on_char_boundary() {
        // Regression: doctrack notes are full of em-dashes (3 bytes each).
        // The old code did `&summary[..297]`, which panicked when byte 297
        // landed inside a multibyte char. Build a body where an em-dash
        // straddles the old byte boundary and a long em-dash-heavy paragraph.
        let body = format!("{}\u{2014}{}", "a".repeat(296), "b".repeat(400));
        let summary = extract_summary(&body);
        assert!(summary.ends_with("..."));
        assert!(summary.chars().count() <= 300);

        let dashes = "\u{2014} ".repeat(400);
        let summary = extract_summary(&dashes);
        assert!(summary.ends_with("..."));
    }

    #[test]
    fn test_extract_summary_short_unchanged() {
        let summary = extract_summary("A short note \u{2014} with an em-dash.");
        assert_eq!(summary, "A short note \u{2014} with an em-dash.");
    }

    #[test]
    fn test_parse_file_ref_with_line() {
        let (path, line) = parse_file_ref("src/auth.rs:42").unwrap();
        assert_eq!(path, PathBuf::from("src/auth.rs"));
        assert_eq!(line, Some(42));
    }

    #[test]
    fn test_parse_file_ref_without_line() {
        let (path, line) = parse_file_ref("src/auth.rs").unwrap();
        assert_eq!(path, PathBuf::from("src/auth.rs"));
        assert_eq!(line, None);
    }

    #[test]
    fn test_looks_like_identifier() {
        assert!(looks_like_identifier("SessionManager"));
        assert!(looks_like_identifier("parse_note"));
        assert!(looks_like_identifier("_private"));
        assert!(!looks_like_identifier("src/main.rs"));
        assert!(!looks_like_identifier("some text"));
        assert!(!looks_like_identifier(""));
    }

    #[test]
    fn test_extract_code_idents() {
        let body = "Uses `SessionManager` to handle `parse_note` from `src/vault.rs`";
        assert_eq!(
            extract_code_idents(body),
            vec!["SessionManager", "parse_note"]
        );
    }

    #[test]
    fn test_extract_code_idents_deduplicates() {
        let body = "`Foo` calls `Foo` again, then `Bar`.";
        assert_eq!(extract_code_idents(body), vec!["Foo", "Bar"]);
    }

    #[test]
    fn test_fenced_blocks_do_not_produce_refs() {
        // Regression: Mermaid node labels and code samples were being mined for
        // symbol names and file paths, manufacturing links a note never made.
        let body = "\
Real prose mentions `SessionManager` and `src/real.rs`.

```mermaid
graph TD
    A[NotASymbol] --> B
```

```rust
fn bogus_symbol() {}
// see src/bogus.rs
```
";
        let prose = strip_fenced_blocks(body);
        assert_eq!(extract_code_idents(&prose), vec!["SessionManager"]);
        assert_eq!(find_backtick_paths(&prose), vec!["src/real.rs"]);
    }

    #[test]
    fn test_unterminated_backtick_does_not_swallow_document() {
        let body = "An `unclosed span\nand a real `Symbol` on the next line.";
        assert_eq!(extract_code_idents(body), vec!["Symbol"]);
    }

    #[test]
    fn test_find_table_paths_reads_the_file_registry() {
        let body = "\
## File Registry

| Source File | Feature | Component |
|------------|---------|-----------|
| src/controllers/UserController.java | user-management | user-controller |
| `src/services/AuthService.java` | authentication | auth-service |

## Features

| Feature | Note | Description | Status |
|---------|------|-------------|--------|
| auth | features/auth.md | Login | active |
";
        assert_eq!(
            find_table_paths(body),
            vec![
                "src/controllers/UserController.java",
                "src/services/AuthService.java",
            ]
        );
    }

    #[test]
    fn test_ref_matches_path() {
        let target = Path::new("/repo/src/auth/session.rs");
        assert!(ref_matches_path(Path::new("session.rs"), target));
        assert!(ref_matches_path(Path::new("auth/session.rs"), target));
        assert!(ref_matches_path(Path::new("src/auth/session.rs"), target));

        // Regression: plain string `ends_with` attached every note about
        // `session.rs` to any file whose name merely ended in those characters.
        assert!(!ref_matches_path(
            Path::new("auth.rs"),
            Path::new("/repo/src/oauth.rs")
        ));
        assert!(!ref_matches_path(Path::new("ssion.rs"), target));
        assert!(!ref_matches_path(Path::new("other/session.rs"), target));
        assert!(!ref_matches_path(Path::new(""), target));
    }

    #[test]
    fn test_mentions_identifier_respects_boundaries() {
        assert!(mentions_identifier("The `Index` is rebuilt.", "Index"));
        assert!(mentions_identifier(
            "calls parse_note() first",
            "parse_note"
        ));
        assert!(mentions_identifier("case-INSENSITIVE match", "insensitive"));

        // Regression: a substring test called `new` documented by "renewal"
        // and `Index` documented by "indexing", hiding real symbol drift.
        assert!(!mentions_identifier("renewal happens nightly", "new"));
        assert!(!mentions_identifier("indexing is incremental", "index"));
        assert!(!mentions_identifier("anything at all", ""));
    }

    #[test]
    fn test_extract_wikilinks_strips_anchors_and_md_suffix() {
        let body = "See [[features/auth#Architecture|Auth]], [[features/auth#^blk1]], \
                    [[features/auth.md]], and local [[#Section]] or [[#^here]].";
        let links = extract_wikilinks(body);
        assert_eq!(
            links,
            vec!["features/auth", "features/auth", "features/auth"]
        );
    }

    #[test]
    fn test_is_vault_internal() {
        assert!(is_vault_internal(Path::new(
            "/v/.doctrack/.obsidian/plugins/x.md"
        )));
        assert!(is_vault_internal(Path::new("/v/.doctrack/.trash/old.md")));
        assert!(is_vault_internal(Path::new(
            "/v/.doctrack/.cache/symbols-v1.json"
        )));
        assert!(!is_vault_internal(Path::new(
            "/v/.doctrack/features/auth.md"
        )));
    }

    #[test]
    fn test_looks_like_path() {
        // Valid paths
        assert!(looks_like_path("src/main.rs"));
        assert!(looks_like_path("auth.py"));
        assert!(looks_like_path("CertificateInfo.java"));
        assert!(looks_like_path("src/config/application.yaml"));

        // Rejected: URLs
        assert!(!looks_like_path("http://localhost:8761/eureka/"));
        assert!(!looks_like_path("https://example.com"));

        // Rejected: API routes
        assert!(!looks_like_path("/actuator/health"));
        assert!(!looks_like_path("/story"));
        assert!(!looks_like_path("/api/v1/users"));

        // Rejected: package notation without extension
        assert!(!looks_like_path("com.example.Foo"));

        // Rejected: misc
        assert!(!looks_like_path("some text"));
        assert!(!looks_like_path(""));
        assert!(!looks_like_path("--verbose"));
        assert!(!looks_like_path("$HOME"));
    }
}
