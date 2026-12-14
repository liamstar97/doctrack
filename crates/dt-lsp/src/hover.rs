use std::fmt::Write;

use tower_lsp::lsp_types::*;

use dt_index::Index;
use dt_index::nav::RefStatus;

use crate::nav;

fn markdown(value: String, range: Option<Range>) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range,
    }
}

/// Handle textDocument/hover. In code, the innermost documented symbol
/// under the cursor wins, and outside every symbol the hover lists the notes
/// for the whole file. In a note, the hover says where the reference under
/// the cursor points.
pub fn handle_hover(index: &Index, params: HoverParams) -> Option<Hover> {
    let pos = params.text_document_position_params;
    let path = pos.text_document.uri.to_file_path().ok()?;

    if let Some(note) = nav::note(index, &path) {
        return note_hover(index, &note, pos.position);
    }

    let symbols = nav::symbols_at(index, &path, pos.position.line);
    if symbols.is_empty() {
        return file_hover(index, &path);
    }
    for sym in &symbols {
        let mentions = nav::naming(index, &path, sym, false);
        if mentions.is_empty() {
            continue;
        }
        let mut content = format!("### {} `{}`\n\n**Documented in:**\n\n", sym.kind, sym.name);
        for m in &mentions {
            let d = &m.doc;
            // Fuzzy links are title-similarity guesses. Say so rather than
            // presenting them as documentation.
            let hint = if d.confidence.is_verified() {
                String::new()
            } else {
                format!(" _({} match)_", d.confidence)
            };
            let _ = writeln!(
                content,
                "- **{}** ({}): {}{} · {}",
                d.note_title,
                d.note_type,
                d.context,
                hint,
                nav::note_links(&d.note_path, m.range.start.line)
            );
        }
        return Some(markdown(content, Some(nav::name_range(sym))));
    }
    None
}

fn file_hover(index: &Index, path: &std::path::Path) -> Option<Hover> {
    let docs = nav::notes_for_file(index, path);
    if docs.is_empty() {
        return None;
    }
    let mut content = format!("### Notes for `{}`\n\n", nav::display_path(index, path));
    for d in &docs {
        let _ = writeln!(
            content,
            "- **{}** ({}): {} · {}",
            d.note_title,
            d.note_type,
            d.context,
            nav::note_links(&d.note_path, 0)
        );
    }
    Some(markdown(content, None))
}

fn note_hover(
    index: &Index,
    note: &dt_index::vault::VaultNote,
    position: Position,
) -> Option<Hover> {
    let Some(r) = nav::ref_at(index, note, position) else {
        return linked_symbols(index, &note.path);
    };
    let mut content = String::new();
    let line = |t: &dt_index::nav::NavTarget| {
        let what = match &t.name {
            Some(n) => format!("`{n}` in `{}:{}`", t.file, t.line + 1),
            None => format!("`{}:{}`", t.file, t.line + 1),
        };
        match nav::file_link(&nav::target_path(index, t), t.line) {
            Some(u) => format!("{what} · [Open]({u})"),
            None => what,
        }
    };
    match r.status {
        RefStatus::Resolved => {
            let _ = writeln!(content, "{}", line(r.target.as_ref()?));
        }
        RefStatus::Moved => {
            let _ = writeln!(
                content,
                "**Moved.** `{}` is now {}",
                r.text,
                line(r.target.as_ref()?)
            );
        }
        RefStatus::Ambiguous => {
            let _ = writeln!(
                content,
                "`{}` matches {} definitions. Add its path, as in `` `name` in `path` ``.\n",
                r.text,
                r.targets.len()
            );
            for t in &r.targets {
                let _ = writeln!(content, "- {}", line(t));
            }
        }
        RefStatus::Missing => {
            let _ = writeln!(
                content,
                "**Missing.** `{}` is not defined where the note says.",
                r.text
            );
        }
        RefStatus::Stale => {
            let _ = writeln!(content, "**Stale.** `{}` is not in the project.", r.text);
        }
    }
    Some(markdown(content, Some(nav::span_range(&r.span))))
}

fn linked_symbols(index: &Index, note_path: &std::path::Path) -> Option<Hover> {
    let refs = index.symbols_for_note(note_path);
    if refs.is_empty() {
        return None;
    }
    let mut content = String::from("### Linked code symbols\n\n");
    for sym_ref in &refs {
        let _ = writeln!(
            content,
            "- `{}` in `{}` ({} match)",
            sym_ref.symbol_id.name,
            nav::display_path(index, &sym_ref.symbol_id.file),
            sym_ref.confidence
        );
    }
    Some(markdown(content, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::*;

    fn hover(fx: &Fixture, rel: &str, line: u32, ch: u32) -> Option<(String, Option<Range>)> {
        let params = HoverParams {
            text_document_position_params: fx.pos(rel, line, ch),
            work_done_progress_params: Default::default(),
        };
        handle_hover(&fx.index, params).map(|h| match h.contents {
            HoverContents::Markup(m) => (m.value, h.range),
            _ => panic!("markdown expected"),
        })
    }

    #[test]
    fn the_innermost_symbol_wins_and_ends_with_links() {
        let fx = Fixture::new("hover-inner");
        let (text, range) = hover(&fx, "src/lib.rs", 3, 1).unwrap();
        assert!(text.contains("`new`"), "{text}");
        assert!(text.contains("**Store**"), "{text}");
        assert!(text.contains("[Open](file://"), "{text}");
        assert!(text.contains("store.md#L15)"), "{text}");
        assert!(text.contains("[Obsidian](obsidian://open?path="), "{text}");
        assert_eq!(range.unwrap().start, Position::new(2, 7));
    }

    #[test]
    fn outside_every_symbol_the_hover_lists_the_files_notes() {
        let fx = Fixture::new("hover-file");
        let (text, range) = hover(&fx, "src/lib.rs", 15, 0).unwrap();
        assert!(text.starts_with("### Notes for `src/lib.rs`"), "{text}");
        assert!(text.contains("**Store**"));
        assert!(range.is_none());
    }

    #[test]
    fn an_undocumented_symbol_has_no_hover() {
        let fx = Fixture::new("hover-none");
        assert!(hover(&fx, "src/lib.rs", 16, 8).is_none());
    }

    #[test]
    fn in_a_note_the_hover_says_where_the_reference_points() {
        let fx = Fixture::new("hover-note");
        let note = ".doctrack/components/store.md";
        let (text, range) = hover(&fx, note, 15, 4).unwrap();
        assert!(text.starts_with("`helper` in `src/lib.rs:13`"), "{text}");
        assert_eq!(range.unwrap().start, Position::new(15, 3));
        let (text, _) = hover(&fx, note, 16, 3).unwrap();
        assert!(text.contains("matches 2 definitions"), "{text}");
        let (text, _) = hover(&fx, note, 10, 8).unwrap();
        assert!(text.starts_with("**Stale.**"), "{text}");
    }
}
