//! Conversion of box tables in plain text to Markdown tables.
//!
//! The pipeline has four stages:
//!
//! 1. [`line::classify_line`] classifies each input line once.
//! 2. [`convert_with_soft_wrap`] collects consecutive table lines into blocks.
//! 3. [`grouping`] decides whether a block groups the lines between rules.
//! 4. [`convert_table_block`] collapses each row group into cells and renders Markdown.

mod grouping;
mod line;

use grouping::{auto_grouping, conservative_grouping};
use line::{Content, LineKind, TableLine, classify_line};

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
    let mut block: Vec<TableLine> = Vec::new();
    let mut previous_was_table = false;

    for raw in input.split_inclusive('\n') {
        let Some(kind) = classify_line(raw) else {
            append_block(
                &mut result,
                &block,
                options,
                soft_wrap,
                &mut previous_was_table,
            );
            block.clear();
            result.markdown.push_str(raw);
            previous_was_table = false;
            continue;
        };
        if kind.is_rule() && starts_new_block(&block) {
            append_block(
                &mut result,
                &block,
                options,
                soft_wrap,
                &mut previous_was_table,
            );
            block.clear();
        }
        block.push(TableLine { raw, kind });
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

/// Whether a rule that follows `block` starts a new table instead of continuing it.
///
/// Two rules in a row after content separate adjacent boxed tables. A rule after a
/// Markdown table ends that table, so it is passed through unchanged.
fn starts_new_block(block: &[TableLine]) -> bool {
    let after_rule_with_content = block.last().is_some_and(|line| line.kind.is_rule())
        && block.iter().any(|line| !line.kind.is_rule());
    after_rule_with_content || is_markdown_table(block)
}

fn append_block(
    result: &mut ParsedTable,
    block: &[TableLine],
    options: Options,
    soft_wrap: SoftWrap,
    previous_was_table: &mut bool,
) {
    if block.is_empty() {
        return;
    }
    let Some(table) = convert_table_block(block, options, soft_wrap) else {
        for line in block {
            result.markdown.push_str(line.raw);
        }
        *previous_was_table = false;
        return;
    };
    if *previous_was_table {
        result.markdown.push('\n');
    }
    result.markdown.push_str(&table.markdown);
    if block.last().is_some_and(|line| line.raw.ends_with('\n')) {
        result.markdown.push('\n');
    }
    result.table_count += 1;
    result.row_count += table.row_count;
    result.column_count = result.column_count.max(table.column_count);
    result.warnings.extend(table.warnings);
    *previous_was_table = true;
}

/// Convert one block of table lines, or return `None` to pass it through unchanged.
fn convert_table_block(
    block: &[TableLine],
    options: Options,
    soft_wrap: SoftWrap,
) -> Option<ParsedTable> {
    if is_markdown_table(block) {
        return None;
    }
    let rule_delimited = match options.row_mode {
        RowMode::Auto => auto_grouping(block, options.first_row_is_header).is_ok(),
        RowMode::Conservative => conservative_grouping(block, options.first_row_is_header).is_ok(),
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
        .map(|group| collapse_group(&group, options.row_mode, separator))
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

/// Group content lines into rows.
///
/// Without rules, or in SingleLine mode, every content line is a row. With rule
/// grouping, rules alone end rows. Otherwise, in a bordered table, a line whose
/// first cell is empty continues the previous row.
fn collect_row_groups<'b, 'a>(
    block: &'b [TableLine<'a>],
    row_mode: RowMode,
    rule_delimited: bool,
) -> Vec<Vec<&'b Content<'a>>> {
    let has_rules = block.iter().any(|line| line.kind.is_rule());
    let mut groups = Vec::new();
    let mut current = Vec::new();

    for line in block {
        match &line.kind {
            LineKind::Rule(_) => {
                if !current.is_empty() {
                    groups.push(std::mem::take(&mut current));
                }
            }
            LineKind::Content(content) => {
                let starts_row = !has_rules
                    || row_mode == RowMode::SingleLine
                    || (!rule_delimited && !content.first_cell_is_empty());
                if !current.is_empty() && starts_row {
                    groups.push(std::mem::take(&mut current));
                }
                current.push(content);
            }
        }
    }
    if !current.is_empty() {
        groups.push(current);
    }
    groups
}

/// A block that is already a Markdown table: a `|` header, a separator, and no rules.
fn is_markdown_table(block: &[TableLine]) -> bool {
    let content = |index: usize| block.get(index).and_then(|line| line.kind.as_content());
    content(0).is_some_and(|header| header.delimiter == '|')
        && content(1).is_some_and(Content::is_markdown_separator)
        && !block.iter().any(|line| line.kind.is_rule())
}

/// Join the cells of a row group column by column. Multiline mode keeps empty
/// fragments to preserve line alignment; other modes omit them.
fn collapse_group(lines: &[&Content], row_mode: RowMode, separator: &str) -> Vec<String> {
    let column_count = lines.iter().map(|line| line.cells.len()).max().unwrap_or(0);
    (0..column_count)
        .map(|column| {
            lines
                .iter()
                .map(|line| line.cells.get(column).copied().unwrap_or("").trim())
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
