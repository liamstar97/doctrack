use tower_lsp::lsp_types::*;

use dt_index::Index;
use dt_index::nav::RefStatus;

use crate::nav;

/// Handle textDocument/documentLink: in a note, every reference that
/// resolves to one place links to its file and line.
pub fn handle_document_link(
    index: &Index,
    params: DocumentLinkParams,
) -> Option<Vec<DocumentLink>> {
    let path = params.text_document.uri.to_file_path().ok()?;
    let note = nav::note(index, &path)?;
    let links = dt_index::nav::note_refs(index, &note)
        .into_iter()
        .filter(|r| matches!(r.status, RefStatus::Resolved | RefStatus::Moved))
        .filter_map(|r| {
            let t = r.target.as_ref()?;
            let tooltip = match &t.name {
                Some(n) => format!("{n} in {}:{}", t.file, t.line + 1),
                None => format!("{}:{}", t.file, t.line + 1),
            };
            Some(DocumentLink {
                range: nav::span_range(&r.span),
                target: nav::file_link(&nav::target_path(index, t), t.line),
                tooltip: Some(tooltip),
                data: None,
            })
        })
        .collect();
    Some(links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn resolved_references_link_to_their_file_and_line() {
        let fx = Fixture::new("links");
        let links = handle_document_link(
            &fx.index,
            DocumentLinkParams {
                text_document: TextDocumentIdentifier {
                    uri: fx.uri(".doctrack/components/store.md"),
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .unwrap();
        let helper = links
            .iter()
            .find(|l| l.range.start == Position::new(15, 3))
            .expect("helper link");
        assert!(
            helper
                .target
                .as_ref()
                .unwrap()
                .as_str()
                .ends_with("src/lib.rs#L13")
        );
        assert_eq!(helper.tooltip.as_deref(), Some("helper in src/lib.rs:13"));
        // The ambiguous `new` and the stale path get no link.
        assert!(!links.iter().any(|l| l.range.start.line == 16));
        assert!(!links.iter().any(|l| l.range.start.line == 10));
    }
}
