use std::path::PathBuf;

use tower_lsp::lsp_types::*;

use dt_index::Index;
use dt_index::symbols::CodeSymbol;

use crate::nav;

/// Handle textDocument/references. In code, the notes that name the symbol
/// under the cursor, each at the line that names it. In a note, every note
/// that names the symbol the reference under the cursor points at.
pub fn handle_references(index: &Index, params: ReferenceParams) -> Option<Vec<Location>> {
    let pos = params.text_document_position;
    let path = pos.text_document.uri.to_file_path().ok()?;
    let with_declaration = params.context.include_declaration;

    let symbols: Vec<(PathBuf, CodeSymbol)> = if let Some(note) = nav::note(index, &path) {
        let r = nav::ref_at(index, &note, pos.position)?;
        nav::followable(&r)
            .into_iter()
            .filter_map(|t| nav::target_symbol(index, t))
            .collect()
    } else {
        let sym = nav::symbol_at(index, &path, pos.position, true)?;
        if nav::naming(index, &path, &sym, false).is_empty() {
            return None;
        }
        vec![(path, sym)]
    };

    let mut out: Vec<Location> = Vec::new();
    for (file, sym) in &symbols {
        if with_declaration && let Ok(uri) = Url::from_file_path(file) {
            out.push(Location {
                uri,
                range: nav::name_range(sym),
            });
        }
        for m in nav::naming(index, file, sym, false) {
            if let Some(loc) = m.location()
                && !out.contains(&loc)
            {
                out.push(loc);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn refs(fx: &Fixture, rel: &str, line: u32, ch: u32, decl: bool) -> Vec<Location> {
        handle_references(
            &fx.index,
            ReferenceParams {
                text_document_position: fx.pos(rel, line, ch),
                context: ReferenceContext {
                    include_declaration: decl,
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .unwrap_or_default()
    }

    #[test]
    fn code_lists_each_note_at_the_line_that_names_it() {
        let fx = Fixture::new("refs-code");
        for ch in [8, 13] {
            let locs = refs(&fx, "src/lib.rs", 12, ch, false);
            let mut got: Vec<(String, u32)> = locs
                .iter()
                .map(|l| (file_of(l), l.range.start.line))
                .collect();
            got.sort();
            assert_eq!(got, vec![("other.md".into(), 6), ("store.md".into(), 15)]);
        }
        let with_decl = refs(&fx, "src/lib.rs", 12, 8, true);
        assert_eq!(with_decl.len(), 3);
        assert_eq!(rel_of(&fx.root, &with_decl[0]), "src/lib.rs");
        // Body line and keyword before the name return nothing.
        assert!(refs(&fx, "src/lib.rs", 13, 0, false).is_empty());
        assert!(refs(&fx, "src/lib.rs", 12, 0, false).is_empty());
    }

    #[test]
    fn a_note_reference_lists_every_note_for_its_symbol() {
        let fx = Fixture::new("refs-note");
        let locs = refs(&fx, ".doctrack/components/store.md", 15, 4, false);
        assert_eq!(locs.len(), 2, "{locs:?}");
    }
}
