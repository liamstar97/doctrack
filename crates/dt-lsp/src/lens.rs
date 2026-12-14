use tower_lsp::lsp_types::*;

use dt_index::Index;

use crate::nav;

/// Handle textDocument/codeLens: "2 notes" above each documented symbol.
/// Title-similarity guesses get no lens. Clicking runs `doctrack.openNotes`
/// with the note lines, which opens the note or asks which one.
pub fn handle_code_lens(index: &Index, params: CodeLensParams) -> Option<Vec<CodeLens>> {
    let path = params.text_document.uri.to_file_path().ok()?;
    if path.starts_with(&index.vault_root) {
        return None;
    }
    let symbols = index.code_symbols.get(&path)?.value().clone();
    let lenses: Vec<CodeLens> = symbols
        .iter()
        .filter_map(|sym| {
            let targets: Vec<nav::NoteTarget> = nav::naming(index, &path, sym, true)
                .iter()
                .filter_map(nav::Mention::target)
                .collect();
            if targets.is_empty() {
                return None;
            }
            let title = match targets.len() {
                1 => "1 note".to_string(),
                n => format!("{n} notes"),
            };
            Some(CodeLens {
                range: nav::name_range(sym),
                command: Some(Command {
                    title,
                    command: nav::OPEN_NOTES.to_string(),
                    arguments: Some(vec![serde_json::to_value(&targets).ok()?]),
                }),
                data: None,
            })
        })
        .collect();
    Some(lenses)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    #[test]
    fn documented_symbols_get_a_note_count() {
        let fx = Fixture::new("lens");
        let lenses = handle_code_lens(
            &fx.index,
            CodeLensParams {
                text_document: TextDocumentIdentifier {
                    uri: fx.uri("src/lib.rs"),
                },
                work_done_progress_params: Default::default(),
                partial_result_params: Default::default(),
            },
        )
        .unwrap();
        let at = |line: u32| lenses.iter().find(|l| l.range.start.line == line);
        let helper = at(12).expect("helper lens");
        let cmd = helper.command.as_ref().unwrap();
        assert_eq!(cmd.command, "doctrack.openNotes");
        assert_eq!(cmd.title, "2 notes");
        let targets: Vec<nav::NoteTarget> =
            serde_json::from_value(cmd.arguments.as_ref().unwrap()[0].clone()).unwrap();
        assert_eq!(targets[0].line, 15);
        assert!(at(2).is_some(), "Index::new is documented");
        assert!(at(16).is_none(), "undocumented gets no lens");
    }
}
