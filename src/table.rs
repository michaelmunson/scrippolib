//! A small box-drawn table.

/// Render `rows` under `headers`, each column as wide as its longest cell. Ends in a newline.
pub fn render<const N: usize>(headers: [&str; N], rows: &[[String; N]]) -> String {
    let mut widths = headers.map(|header| header.chars().count());
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let rule = |left: &str, middle: &str, right: &str| {
        let segments = widths.map(|width| "─".repeat(width + 2));
        format!("{left}{}{right}\n", segments.join(middle))
    };
    let line = |cells: [&str; N]| {
        let cells: Vec<_> = cells
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!(" {cell:<width$} "))
            .collect();
        format!("│{}│\n", cells.join("│"))
    };

    let mut out = rule("┌", "┬", "┐");
    out += &line(headers);
    out += &rule("├", "┼", "┤");
    for row in rows {
        out += &line(std::array::from_fn(|column| row[column].as_str()));
    }
    out += &rule("└", "┴", "┘");
    out
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn columns_fit_the_longest_cell_or_header() {
        let rows = [
            ["a".to_string(), "1.0.0".to_string()],
            ["longer-name".to_string(), "2".to_string()],
        ];
        assert_eq!(
            render(["NAME", "VERSION"], &rows),
            "\
┌─────────────┬─────────┐
│ NAME        │ VERSION │
├─────────────┼─────────┤
│ a           │ 1.0.0   │
│ longer-name │ 2       │
└─────────────┴─────────┘
"
        );
    }
}
