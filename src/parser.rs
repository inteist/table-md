use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowMode {
    #[default]
    Auto,
    SingleLine,
    Multiline,
    Conservative,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoftWrap {
    LineBreak,
    Space,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub first_row_is_header: bool,
    pub row_mode: RowMode,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            first_row_is_header: true,
            row_mode: RowMode::Auto,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedTable {
    pub markdown: String,
    pub table_count: usize,
    pub row_count: usize,
    pub column_count: usize,
    pub warnings: Vec<String>,
}

pub fn convert(input: &str) -> ParsedTable {
    convert_with_options(input, Options::default())
}

pub fn parse_ascii_table(input: &str, first_row_is_header: bool) -> ParsedTable {
    convert_with_options(
        input,
        Options {
            first_row_is_header,
            ..Options::default()
        },
    )
}

pub fn convert_with_options(input: &str, options: Options) -> ParsedTable {
    convert_with_soft_wrap(input, options, SoftWrap::LineBreak)
}

pub fn convert_with_soft_wrap(input: &str, options: Options, soft_wrap: SoftWrap) -> ParsedTable {
    let mut result = ParsedTable {
        markdown: String::new(),
        table_count: 0,
        row_count: 0,
        column_count: 0,
        warnings: Vec::new(),
    };
    let mut block = Vec::new();
    let mut previous_was_table = false;

    for line in input.split_inclusive('\n') {
        let trimmed = line.trim();
        if is_horizontal_rule(trimmed) || detect_cell_delimiter(trimmed).is_some() {
            if is_horizontal_rule(trimmed)
                && ((block
                    .last()
                    .is_some_and(|line: &&str| is_horizontal_rule(line.trim()))
                    && block
                        .iter()
                        .any(|line| detect_cell_delimiter(line.trim()).is_some()))
                    || is_markdown_table(&block))
            {
                append_block(
                    &mut result,
                    &block,
                    options,
                    soft_wrap,
                    &mut previous_was_table,
                );
                block.clear();
            }
            block.push(line);
        } else {
            append_block(
                &mut result,
                &block,
                options,
                soft_wrap,
                &mut previous_was_table,
            );
            block.clear();
            result.markdown.push_str(line);
            previous_was_table = false;
        }
    }
    append_block(
        &mut result,
        &block,
        options,
        soft_wrap,
        &mut previous_was_table,
    );

    if result.table_count == 0 && !input.trim().is_empty() {
        result
            .warnings
            .push("No box-table rows were found; input was left unchanged.".into());
    }
    result
}

fn append_block(
    result: &mut ParsedTable,
    block: &[&str],
    options: Options,
    soft_wrap: SoftWrap,
    previous_was_table: &mut bool,
) {
    if block.is_empty() {
        return;
    }
    let Some(table) = convert_table_block(block, options, soft_wrap) else {
        for line in block {
            result.markdown.push_str(line);
        }
        *previous_was_table = false;
        return;
    };
    if *previous_was_table {
        result.markdown.push('\n');
    }
    result.markdown.push_str(&table.markdown);
    if block.last().is_some_and(|line| line.ends_with('\n')) {
        result.markdown.push('\n');
    }
    result.table_count += 1;
    result.row_count += table.row_count;
    result.column_count = result.column_count.max(table.column_count);
    result.warnings.extend(table.warnings);
    *previous_was_table = true;
}

fn convert_table_block(
    block: &[&str],
    options: Options,
    soft_wrap: SoftWrap,
) -> Option<ParsedTable> {
    if is_markdown_table(block) {
        return None;
    }
    let rule_delimited = match options.row_mode {
        RowMode::Auto => auto_rule_delimited(block, options.first_row_is_header),
        RowMode::Conservative => is_rule_delimited_unicode_grid(block, options.first_row_is_header),
        RowMode::SingleLine => false,
        RowMode::Multiline => true,
    };
    let separator = if rule_delimited && soft_wrap == SoftWrap::Space {
        " "
    } else {
        "<br>"
    };
    let groups = collect_row_groups(block, options.row_mode, rule_delimited);
    let mut rows: Vec<Vec<String>> = groups
        .into_iter()
        .map(|group| collapse_group(group, options.row_mode, separator))
        .collect();
    let column_count = rows.iter().map(Vec::len).max()?;
    let mut warnings = Vec::new();

    for (index, row) in rows.iter_mut().enumerate() {
        if row.len() != column_count {
            warnings.push(format!(
                "Row {} has {} columns; padded to {column_count}.",
                index + 1,
                row.len()
            ));
            row.resize(column_count, String::new());
        }
    }
    let header = if options.first_row_is_header {
        rows.remove(0)
    } else {
        (1..=column_count)
            .map(|index| format!("Column {index}"))
            .collect()
    };
    if rows.is_empty() {
        warnings.push("Only a header row was found.".into());
    }
    Some(ParsedTable {
        markdown: render_markdown_table(&header, &rows),
        table_count: 1,
        row_count: rows.len(),
        column_count,
        warnings,
    })
}

fn collect_row_groups<'a>(
    block: &[&'a str],
    row_mode: RowMode,
    rule_delimited: bool,
) -> Vec<Vec<&'a str>> {
    let has_rules = block.iter().any(|line| is_horizontal_rule(line.trim()));
    let mut groups = Vec::new();
    let mut current = Vec::new();

    for line in block {
        let trimmed = line.trim();
        if is_horizontal_rule(trimmed) {
            if !current.is_empty() {
                groups.push(std::mem::take(&mut current));
            }
        } else if let Some(delimiter) = detect_cell_delimiter(trimmed) {
            let starts_row = !has_rules
                || row_mode == RowMode::SingleLine
                || (!rule_delimited && !split_cells(trimmed, delimiter)[0].trim().is_empty());
            if !current.is_empty() && starts_row {
                groups.push(std::mem::take(&mut current));
            }
            current.push(trimmed);
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// Infer grouping from the rules and content that are present, without requiring outer borders.
fn auto_rule_delimited(block: &[&str], first_row_is_header: bool) -> bool {
    let rules: Option<Vec<_>> = block
        .iter()
        .filter_map(|line| parse_rule(line.trim()))
        .map(|rule| rule.widths)
        .collect();
    let Some(rules) = rules else {
        return false;
    };
    let Some(widths) = rules.first() else {
        return false;
    };
    if rules.iter().any(|rule| rule != widths) {
        return false;
    }
    let Some(vertical) = block
        .iter()
        .find_map(|line| detect_cell_delimiter(line.trim()))
    else {
        return false;
    };
    let bands: Vec<_> = block
        .split(|line| is_horizontal_rule(line.trim()))
        .filter(|band| !band.is_empty())
        .collect();
    bands.len() > usize::from(first_row_is_header) + 1
        && bands.iter().all(|band| {
            classify_grid_band(band, widths, vertical, GridPolicy::AllowPadded).is_some()
        })
}

/// A line recognized as a table border, even when its geometry is damaged.
struct Rule {
    /// Trusted column widths, absent for damaged but recognizable borders.
    widths: Option<Vec<usize>>,
}

/// Recognize borders leniently and measure only those with trustworthy geometry.
fn parse_rule(line: &str) -> Option<Rule> {
    is_horizontal_rule(line).then(|| Rule {
        widths: measure_rule(line),
    })
}

/// Measure well-formed rules, ignoring whitespace and counting colons as strokes.
///
/// Callers must first recognize the line with `is_horizontal_rule` (or use
/// `parse_rule`): this function checks only geometry, so it measures some lines
/// that recognition rejects, such as `+:::+`, whose only strokes are colons.
fn measure_rule(line: &str) -> Option<Vec<usize>> {
    let mut chars = line
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .map(normalize_rule_char);
    if !matches!(chars.next()?, '+' | '┌' | '├' | '└')
        || !matches!(chars.next_back()?, '+' | '┐' | '┤' | '┘')
    {
        return None;
    }
    let mut widths = Vec::new();
    let mut width = 0;
    for ch in chars {
        match ch {
            '─' => width += 1,
            '+' | '┬' | '┼' | '┴' if width > 0 => {
                widths.push(width);
                width = 0;
            }
            _ => return None,
        }
    }
    if width == 0 {
        return None;
    }
    widths.push(width);
    Some(widths)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GridPolicy {
    /// Conservative mode requires evidence of collapsed padding and rejects aligned records.
    RequireCollapsed,
    /// Auto mode also permits fully padded bands, but not mixed aligned/collapsed records.
    AllowPadded,
}

/// Normalize a rule character without allocating or changing its junction position.
fn normalize_rule_char(ch: char) -> char {
    match ch {
        '-' | '=' | ':' => '─',
        ch if is_unicode_horizontal_stroke(ch) => '─',
        '┌'..='┏' | '╔' | '╒' | '╓' | '╭' => '┌',
        '┐'..='┓' | '╗' | '╕' | '╖' | '╮' => '┐',
        '└'..='┗' | '╚' | '╘' | '╙' | '╰' => '└',
        '┘'..='┛' | '╝' | '╛' | '╜' | '╯' => '┘',
        '├'..='┣' | '╠' | '╞' | '╟' => '├',
        '┤'..='┫' | '╣' | '╡' | '╢' => '┤',
        '┬'..='┳' | '╦' | '╤' | '╥' => '┬',
        '┴'..='┻' | '╩' | '╧' | '╨' => '┴',
        '┼'..='╋' | '╬' | '╪' | '╫' => '┼',
        _ => ch,
    }
}

/// Validate Conservative grouping: complete, exact-style Unicode borders and lost padding.
fn is_rule_delimited_unicode_grid(block: &[&str], first_row_is_header: bool) -> bool {
    let [top, body @ .., bottom] = block else {
        return false;
    };
    let top = top.trim();
    let (top_rule, divider, bottom_rule, horizontal, vertical) = match top.chars().next() {
        Some('╭') => (['╭', '┬', '╮'], ['├', '┼', '┤'], ['╰', '┴', '╯'], '─', '│'),
        Some('┌') => (['┌', '┬', '┐'], ['├', '┼', '┤'], ['└', '┴', '┘'], '─', '│'),
        Some('┏') => (['┏', '┳', '┓'], ['┣', '╋', '┫'], ['┗', '┻', '┛'], '━', '┃'),
        Some('╔') => (['╔', '╦', '╗'], ['╠', '╬', '╣'], ['╚', '╩', '╝'], '═', '║'),
        _ => return false,
    };
    // The corner match above already restricts `top` to Unicode border lines.
    let Some(widths) = measure_rule(top) else {
        return false;
    };
    let render_rule = |[left, junction, right]: [char; 3]| {
        let runs: Vec<_> = widths
            .iter()
            .map(|&width| horizontal.to_string().repeat(width))
            .collect();
        format!("{left}{}{right}", runs.join(&junction.to_string()))
    };
    if top != render_rule(top_rule) || bottom.trim() != render_rule(bottom_rule) {
        return false;
    }

    let divider = render_rule(divider);
    let mut dividers = 0;
    let mut band_start = 0;
    let mut saw_wrap = false;
    for (index, line) in body.iter().enumerate() {
        if !is_horizontal_rule(line.trim()) {
            continue;
        }
        if line.trim() != divider {
            return false;
        }
        let Some(wrap) = classify_grid_band(
            &body[band_start..index],
            &widths,
            vertical,
            GridPolicy::RequireCollapsed,
        ) else {
            return false;
        };
        saw_wrap |= wrap;
        dividers += 1;
        band_start = index + 1;
    }
    dividers > usize::from(first_row_is_header)
        && classify_grid_band(
            &body[band_start..],
            &widths,
            vertical,
            GridPolicy::RequireCollapsed,
        )
        .is_some_and(|wrap| saw_wrap || wrap)
}

/// Return whether a valid band contains shortened continuation cells, or `None`
/// for inconsistent columns or a mixture of aligned records and shortened continuations.
fn classify_grid_band(
    lines: &[&str],
    widths: &[usize],
    vertical: char,
    policy: GridPolicy,
) -> Option<bool> {
    if lines.is_empty() {
        return None;
    }
    let mut saw_wrap = false;
    let mut saw_aligned_row = false;
    for (index, line) in lines.iter().map(|line| line.trim()).enumerate() {
        if detect_cell_delimiter(line) != Some(vertical) {
            return None;
        }
        let cells = split_cells(line, vertical);
        if cells.len() != widths.len() {
            return None;
        }
        if index > 0 {
            let shortened = cells.iter().zip(widths).any(|(cell, &width)| {
                UnicodeWidthStr::width(*cell) < width && !cell.chars().any(char::is_control)
            });
            if !shortened && !cells[0].trim().is_empty() {
                if policy == GridPolicy::RequireCollapsed {
                    return None;
                }
                saw_aligned_row = true;
            }
            saw_wrap |= shortened;
        }
    }
    (!(saw_aligned_row && saw_wrap)
        && (lines.len() == 1 || saw_wrap || policy == GridPolicy::AllowPadded))
        .then_some(saw_wrap)
}

fn is_unicode_horizontal_stroke(ch: char) -> bool {
    matches!(ch, '─' | '━' | '═' | '╌' | '╍' | '┄' | '┅' | '┈' | '┉')
}

/// Recognize border characters without measuring or allocating, including damaged rules.
fn is_horizontal_rule(line: &str) -> bool {
    if detect_cell_delimiter(line).is_some() {
        return false;
    }
    let mut has_corner = false;
    let mut has_stroke = false;
    for ch in line.chars().filter(|ch| !ch.is_whitespace()) {
        match ch {
            '+' => has_corner = true,
            '-' | '=' => has_stroke = true,
            ':' => {}
            _ if is_unicode_horizontal_stroke(ch) => has_stroke = true,
            '\u{250c}'..='\u{254b}' | '\u{2552}'..='\u{256c}' | '\u{256d}'..='\u{2570}' => {
                has_corner = true;
            }
            _ => return false,
        }
    }
    has_corner && has_stroke
}

fn detect_cell_delimiter(line: &str) -> Option<char> {
    ['|', '│', '┃', '║'].into_iter().find(|delimiter| {
        line.starts_with(*delimiter) && line.ends_with(*delimiter) && line.chars().count() >= 2
    })
}

fn split_cells(line: &str, delimiter: char) -> Vec<&str> {
    let inner = &line[delimiter.len_utf8()..line.len() - delimiter.len_utf8()];
    let mut cells = Vec::new();
    let mut start = 0;
    let mut backslashes = 0;
    for (index, ch) in inner.char_indices() {
        let is_delimiter = if delimiter == '|' {
            ch == '|' && backslashes % 2 == 0
        } else {
            matches!(ch, '│' | '┃' | '║')
        };
        if is_delimiter {
            cells.push(&inner[start..index]);
            start = index + ch.len_utf8();
        }
        backslashes = if ch == '\\' { backslashes + 1 } else { 0 };
    }
    cells.push(&inner[start..]);
    cells
}

fn is_markdown_table(block: &[&str]) -> bool {
    block
        .first()
        .is_some_and(|line| detect_cell_delimiter(line.trim()) == Some('|'))
        && block
            .get(1)
            .is_some_and(|line| is_markdown_separator(line.trim()))
        && !block.iter().any(|line| is_horizontal_rule(line.trim()))
}

fn is_markdown_separator(line: &str) -> bool {
    if detect_cell_delimiter(line) != Some('|') {
        return false;
    }
    split_cells(line, '|').iter().all(|cell| {
        let rule = cell.trim().trim_matches(':');
        rule.len() >= 3 && rule.chars().all(|ch| ch == '-')
    })
}

fn collapse_group(lines: Vec<&str>, row_mode: RowMode, separator: &str) -> Vec<String> {
    let parsed: Vec<Vec<&str>> = lines
        .into_iter()
        .map(|line| split_cells(line, detect_cell_delimiter(line).unwrap()))
        .collect();
    let column_count = parsed.iter().map(Vec::len).max().unwrap_or(0);
    (0..column_count)
        .map(|column| {
            parsed
                .iter()
                .map(|line| line.get(column).copied().unwrap_or("").trim())
                .filter(|cell| row_mode == RowMode::Multiline || !cell.is_empty())
                .map(escape_markdown_cell)
                .collect::<Vec<_>>()
                .join(separator)
        })
        .collect()
}

fn escape_markdown_cell(cell: &str) -> String {
    let mut escaped = String::new();
    let mut backslashes = 0;
    for ch in cell.chars() {
        if ch == '|' && backslashes % 2 == 0 {
            escaped.push('\\');
        }
        escaped.push(ch);
        backslashes = if ch == '\\' { backslashes + 1 } else { 0 };
    }
    escaped
}

fn render_markdown_table(header: &[String], body: &[Vec<String>]) -> String {
    let mut lines = Vec::with_capacity(body.len() + 2);
    lines.push(render_markdown_row(header));
    lines.push(render_markdown_row(&vec!["---".to_string(); header.len()]));
    lines.extend(body.iter().map(|row| render_markdown_row(row)));
    lines.join("\n")
}

fn render_markdown_row(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognized_rules_preserve_measured_geometry() {
        for (line, widths) in [
            ("+---+---+", vec![3, 3]),
            ("+ --- + --- +", vec![3, 3]),
            ("+:===+==:+", vec![4, 3]),
            ("┝━━━┿━━━━┥", vec![3, 4]),
        ] {
            assert!(is_horizontal_rule(line), "not recognized: {line}");
            assert_eq!(measure_rule(line), Some(widths.clone()), "{line}");
            assert_eq!(parse_rule(line).unwrap().widths, Some(widths), "{line}");
        }
    }

    #[test]
    fn damaged_rules_are_recognized_but_not_measured() {
        for line in ["+---+---", "├───┼───", "───┼───", "┌───", "---+"]
        {
            let rule = parse_rule(line).unwrap_or_else(|| panic!("not recognized: {line}"));
            assert!(rule.widths.is_none(), "unexpected geometry: {line}");
            assert!(is_horizontal_rule(line), "not recognized as a rule: {line}");
        }
        for line in ["---", "───", "│ - ║", "┌─oops─┐"] {
            assert!(
                parse_rule(line).is_none(),
                "recognized prose as a rule: {line}"
            );
        }
    }
}
