use tower_lsp::lsp_types::*;

use dt_index::Index;

/// True when every character of `query` appears in `text` in order, ignoring
/// case.
fn subsequence(query: &str, text: &str) -> bool {
    let mut chars = text.chars().flat_map(char::to_lowercase);
    query
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_whitespace())
        .all(|q| chars.any(|c| c == q))
}

/// Handle workspace/symbol: find notes by title, alias or file name.
#[allow(deprecated)]
pub fn handle_workspace_symbol(
    index: &Index,
    params: WorkspaceSymbolParams,
) -> Vec<SymbolInformation> {
    let query = params.query.trim();
    let mut hits: Vec<(u8, SymbolInformation)> = Vec::new();
    for entry in index.vault_notes.iter() {
        let note = entry.value();
        let stem = note
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let names = std::iter::once(&note.title)
            .chain(note.frontmatter.aliases.iter())
            .chain(std::iter::once(&stem));
        let lower = query.to_lowercase();
        let rank = names
            .filter_map(|n| {
                let n_lower = n.to_lowercase();
                if query.is_empty() || n_lower.starts_with(&lower) {
                    Some(0)
                } else if n_lower.contains(&lower) {
                    Some(1)
                } else if subsequence(query, n) {
                    Some(2)
                } else {
                    None
                }
            })
            .min();
        let (Some(rank), Ok(uri)) = (rank, Url::from_file_path(&note.path)) else {
            continue;
        };
        hits.push((
            rank,
            SymbolInformation {
                name: note.title.clone(),
                kind: SymbolKind::FILE,
                tags: None,
                deprecated: None,
                location: Location {
                    uri,
                    range: Range::default(),
                },
                container_name: Some(format!("doctrack {}", note.note_type)),
            },
        ));
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    hits.into_iter().take(200).map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn find(fx: &Fixture, q: &str) -> Vec<String> {
        handle_workspace_symbol(
            &fx.index,
            WorkspaceSymbolParams {
                query: q.to_string(),
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .into_iter()
        .map(|s| s.name)
        .collect()
    }

    #[test]
    fn notes_are_found_by_title_alias_and_fuzzy_letters() {
        let fx = Fixture::new("wsym");
        assert_eq!(find(&fx, "store"), vec!["Store"]);
        assert_eq!(find(&fx, "index build"), vec!["Store"]);
        assert_eq!(find(&fx, "othr"), vec!["Other"]);
        assert!(find(&fx, "zzz").is_empty());
        assert_eq!(find(&fx, "").len(), 2);
    }
}
