//! Note shape checks: catch the long bullets and bullet walls that make a note
//! hard for a person to skim.

/// The most words one bullet should hold. A longer one is a paragraph in
/// disguise: split it, or move the detail into a table or a collapsed callout.
pub const BULLET_MAX_WORDS: usize = 60;

/// The most items one list should hold before it becomes a wall. A longer list
/// reads better as a table, or split under headings.
pub const LIST_MAX_ITEMS: usize = 15;

/// What one pass over a note body found.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Shape {
    /// Bullets over `BULLET_MAX_WORDS` words, as `(line number, words)`.
    pub long_bullets: Vec<(usize, usize)>,
    /// Lists over `LIST_MAX_ITEMS` items, as `(first line number, items)`.
    pub long_lists: Vec<(usize, usize)>,
}

/// The text of a list item (`- x`, `* x`, `+ x`, `1. x`, `1) x`), if the line
/// starts one. Task boxes count as items.
fn list_item(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if let Some(rest) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        return Some(rest);
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && digits < 4 {
        let rest = &t[digits..];
        if let Some(r) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            return Some(r);
        }
    }
    None
}

fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

/// Scan a note body (frontmatter already removed). Fenced code and callouts
/// (`>` lines) are skipped: a collapsed callout is where long detail belongs.
/// Line numbers count from 1 within the body.
pub fn scan(body: &str) -> Shape {
    let mut shape = Shape::default();
    let mut fence: Option<&str> = None;
    // The open list: (first line, top-level indent, items).
    let mut list: Option<(usize, usize, usize)> = None;
    // The bullet being read: (line, words).
    let mut bullet: Option<(usize, usize)> = None;

    let close_bullet = |bullet: &mut Option<(usize, usize)>, shape: &mut Shape| {
        if let Some((line, words)) = bullet.take()
            && words > BULLET_MAX_WORDS
        {
            shape.long_bullets.push((line, words));
        }
    };
    let close_list = |list: &mut Option<(usize, usize, usize)>, shape: &mut Shape| {
        if let Some((line, _, items)) = list.take()
            && items > LIST_MAX_ITEMS
        {
            shape.long_lists.push((line, items));
        }
    };

    for (i, line) in body.lines().enumerate() {
        let n = i + 1;
        let trimmed = line.trim();
        if let Some(open) = fence {
            if trimmed.starts_with(open) {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            close_bullet(&mut bullet, &mut shape);
            close_list(&mut list, &mut shape);
            fence = Some(&trimmed[..3]);
            continue;
        }
        if trimmed.starts_with('>') {
            close_bullet(&mut bullet, &mut shape);
            close_list(&mut list, &mut shape);
            continue;
        }
        if trimmed.is_empty() {
            close_bullet(&mut bullet, &mut shape);
            continue;
        }
        if let Some(text) = list_item(line) {
            close_bullet(&mut bullet, &mut shape);
            let ind = indent(line);
            match list {
                Some((_, top, ref mut items)) if ind <= top => *items += 1,
                Some(_) => {}
                None => list = Some((n, ind, 1)),
            }
            bullet = Some((n, text.split_whitespace().count()));
            continue;
        }
        if let Some((_, ref mut words)) = bullet
            && indent(line) > 0
        {
            // A wrapped continuation line of the same bullet.
            *words += trimmed.split_whitespace().count();
            continue;
        }
        if list.is_some() && indent(line) > 0 {
            // A paragraph inside a list item.
            continue;
        }
        close_bullet(&mut bullet, &mut shape);
        close_list(&mut list, &mut shape);
    }
    close_bullet(&mut bullet, &mut shape);
    close_list(&mut list, &mut shape);
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_long_bullets_including_wrapped_lines() {
        let long = "word ".repeat(40);
        let body = format!("- short one\n- {long}\n  {long}\n- fine\n");
        let s = scan(&body);
        assert_eq!(s.long_bullets, vec![(2, 80)]);
        assert!(s.long_lists.is_empty());
    }

    #[test]
    fn counts_top_level_items_only_and_skips_fences_and_callouts() {
        let mut body = String::new();
        for i in 0..16 {
            body.push_str(&format!("- item {i}\n  - nested\n"));
        }
        body.push_str("\n```\n- not a list\n```\n> [!info]- Details\n> - ");
        body.push_str(&"word ".repeat(80));
        body.push('\n');
        let s = scan(&body);
        assert_eq!(s.long_lists, vec![(1, 16)]);
        assert!(s.long_bullets.is_empty());
    }

    #[test]
    fn a_heading_ends_a_list() {
        let mut body = String::new();
        for _ in 0..10 {
            body.push_str("1. step\n");
        }
        body.push_str("\n## Next\n\n");
        for _ in 0..10 {
            body.push_str("1. step\n");
        }
        assert!(scan(&body).long_lists.is_empty());
    }
}
