use tower_lsp::lsp_types::*;

use dt_index::Index;

use crate::nav;

/// Handle textDocument/definition. From code, jump to the note lines that
/// mention the symbol whose declaration name is under the cursor. From a note,
/// follow the reference under the cursor.
pub fn handle_goto_definition(
    index: &Index,
    params: GotoDefinitionParams,
) -> Option<GotoDefinitionResponse> {
    let pos = params.text_document_position_params;
    let path = pos.text_document.uri.to_file_path().ok()?;

    let locations: Vec<Location> = if let Some(note) = nav::note(index, &path) {
        let r = nav::ref_at(index, &note, pos.position)?;
        nav::followable(&r)
            .into_iter()
            .filter_map(|t| nav::target_location(index, t))
            .collect()
    } else {
        let sym = nav::symbol_at(index, &path, pos.position, true)?;
        nav::mentions(index, &path, &sym, false)
            .iter()
            .filter_map(nav::Mention::location)
            .collect()
    };

    match locations.len() {
        0 => None,
        1 => locations
            .into_iter()
            .next()
            .map(GotoDefinitionResponse::Scalar),
        _ => Some(GotoDefinitionResponse::Array(locations)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn go(fx: &Fixture, rel: &str, line: u32, ch: u32) -> Vec<Location> {
        let params = GotoDefinitionParams {
            text_document_position_params: fx.pos(rel, line, ch),
            work_done_progress_params: Default::default(),
            partial_result_params: Default::default(),
        };
        match handle_goto_definition(&fx.index, params) {
            None => vec![],
            Some(GotoDefinitionResponse::Scalar(l)) => vec![l],
            Some(GotoDefinitionResponse::Array(v)) => v,
            Some(GotoDefinitionResponse::Link(_)) => panic!("no links expected"),
        }
    }

    #[test]
    fn from_code_lands_on_the_note_line_that_names_the_symbol() {
        let fx = Fixture::new("def-code");
        // Cursor on `Index::new`'s name (line 2, `new` at cols 7..10).
        for ch in [8, 10] {
            let locs = go(&fx, "src/lib.rs", 2, ch);
            assert_eq!(locs.len(), 1, "{locs:?}");
            assert_eq!(file_of(&locs[0]), "store.md");
            assert_eq!(locs[0].range.start, Position::new(14, 3));
        }
        // Inside `Index::new`'s body and on `pub` before `new` return nothing.
        assert!(go(&fx, "src/lib.rs", 3, 2).is_empty());
        assert!(go(&fx, "src/lib.rs", 2, 0).is_empty());
    }

    #[test]
    fn from_a_note_follows_the_reference_under_the_cursor() {
        let fx = Fixture::new("def-note");
        let note = ".doctrack/components/store.md";
        // `helper` on line 15, not the first reference in the file.
        let locs = go(&fx, note, 15, 4);
        assert_eq!(locs.len(), 1);
        assert_eq!(rel_of(&fx.root, &locs[0]), "src/lib.rs");
        assert_eq!(locs[0].range.start, Position::new(12, 7));
        // A bare `new` names two methods.
        assert_eq!(go(&fx, note, 16, 3).len(), 2);
        // Prose with no reference goes nowhere.
        assert!(go(&fx, note, 8, 2).is_empty());
        // A stale path has no target.
        assert!(go(&fx, note, 10, 8).is_empty());
    }
}
