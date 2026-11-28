//! Decide whether a table block groups the lines between rules into one row.
//!
//! The decision has two steps:
//!
//! 1. [`analyze`] collects facts about the block into [`GridEvidence`]: the
//!    shared column widths of its rules, the content delimiter, and the shape of
//!    each band (the content lines between two rules).
//! 2. A policy per row mode ([`auto_grouping`], [`conservative_grouping`])
//!    decides from those facts. Each policy returns the [`Fallback`] reason when
//!    it does not group, so callers and tests can see why.
//!
//! Every fallback applies to the whole table.

use unicode_width::UnicodeWidthStr;

use super::line::{Content, TableLine};

/// Why a block is not grouped by rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fallback {
    /// Rules do not split the body into at least two sections.
    NoBodyDividers,
    /// A recognized rule is damaged and has no trusted column widths.
    UnmeasurableRule,
    /// Two rules have different column widths.
    RuleWidthsDiffer,
    /// A content line has a different delimiter or column count than the rules.
    InconsistentColumns,
    /// A band mixes aligned records with shortened continuation lines.
    MixedSection,
    /// Conservative only: the block is not a complete grid in one exact Unicode style.
    NotExactUnicodeGrid,
    /// Conservative only: a band shows no sign of lost padding.
    NoLostPadding,
}

/// Facts about a block whose rules all share one measured geometry.
struct GridEvidence<'b, 'a> {
    /// Column widths shared by every rule.
    widths: &'b [usize],
    /// The delimiter of the first content line.
    delimiter: char,
    /// One entry per band, in order; `None` for a band with inconsistent columns.
    bands: Vec<Option<BandShape>>,
    /// The classified block, for policies that check exact rule text.
    lines: &'b [TableLine<'a>],
}

/// How the lines after the first line of a band compare with the column widths.
#[derive(Clone, Copy)]
struct BandShape {
    line_count: usize,
    /// A later line fills every column and has a nonempty first cell, so it
    /// looks like a separate record.
    has_aligned_record: bool,
    /// A later line has a cell narrower than its column, a sign of lost padding.
    has_shortened_line: bool,
}

/// Auto mode: group by rules when every rule is measurable with the same widths,
/// every content line matches those columns, and no band mixes aligned records
/// with shortened continuation lines. Outer borders and exact styles are optional.
pub(super) fn auto_grouping(
    lines: &[TableLine],
    first_row_is_header: bool,
) -> Result<(), Fallback> {
    let evidence = analyze(lines, first_row_is_header)?;
    for band in &evidence.bands {
        let band = band.ok_or(Fallback::InconsistentColumns)?;
        if band.has_aligned_record && band.has_shortened_line {
            return Err(Fallback::MixedSection);
        }
    }
    Ok(())
}

/// Conservative mode: in addition to consistent columns, require a complete grid
/// in one exact Unicode style and signs of lost padding. Every band must be a
/// single line or contain shortened lines and no aligned records, and at least one
/// band must contain a shortened line.
pub(super) fn conservative_grouping(
    lines: &[TableLine],
    first_row_is_header: bool,
) -> Result<(), Fallback> {
    let evidence = analyze(lines, first_row_is_header)?;
    if !is_exact_unicode_grid(&evidence) {
        return Err(Fallback::NotExactUnicodeGrid);
    }
    let mut saw_shortened_line = false;
    for band in &evidence.bands {
        let band = band.ok_or(Fallback::InconsistentColumns)?;
        if band.has_aligned_record || (band.line_count > 1 && !band.has_shortened_line) {
            return Err(Fallback::NoLostPadding);
        }
        saw_shortened_line |= band.has_shortened_line;
    }
    if saw_shortened_line {
        Ok(())
    } else {
        Err(Fallback::NoLostPadding)
    }
}

/// Collect the facts that both policies need, or the first reason that rules out
/// grouping in every mode.
fn analyze<'b, 'a>(
    lines: &'b [TableLine<'a>],
    first_row_is_header: bool,
) -> Result<GridEvidence<'b, 'a>, Fallback> {
    let mut widths: Option<&[usize]> = None;
    for rule in lines.iter().filter_map(|line| line.kind.as_rule()) {
        let rule_widths = rule.widths.as_deref().ok_or(Fallback::UnmeasurableRule)?;
        match widths {
            None => widths = Some(rule_widths),
            Some(first) if first != rule_widths => return Err(Fallback::RuleWidthsDiffer),
            Some(_) => {}
        }
    }
    let Some(widths) = widths else {
        return Err(Fallback::NoBodyDividers);
    };

    let bands: Vec<Vec<&Content>> = lines
        .split(|line| line.kind.is_rule())
        .filter(|band| !band.is_empty())
        .map(|band| {
            band.iter()
                .filter_map(|line| line.kind.as_content())
                .collect()
        })
        .collect();
    if bands.len() <= usize::from(first_row_is_header) + 1 {
        return Err(Fallback::NoBodyDividers);
    }
    let delimiter = bands[0][0].delimiter;
    Ok(GridEvidence {
        widths,
        delimiter,
        bands: bands
            .iter()
            .map(|band| band_shape(band, widths, delimiter))
            .collect(),
        lines,
    })
}

/// Describe one band, or return `None` if a line has another delimiter or column count.
fn band_shape(band: &[&Content], widths: &[usize], delimiter: char) -> Option<BandShape> {
    let mut shape = BandShape {
        line_count: band.len(),
        has_aligned_record: false,
        has_shortened_line: false,
    };
    for (index, content) in band.iter().enumerate() {
        if content.delimiter != delimiter || content.cells.len() != widths.len() {
            return None;
        }
        if index == 0 {
            continue;
        }
        let shortened = content.cells.iter().zip(widths).any(|(cell, &width)| {
            UnicodeWidthStr::width(*cell) < width && !cell.chars().any(char::is_control)
        });
        if shortened {
            shape.has_shortened_line = true;
        } else if !content.first_cell_is_empty() {
            shape.has_aligned_record = true;
        }
    }
    Some(shape)
}

/// Check that the block is one complete Unicode grid in a single exact style:
/// a top rule, a bottom rule, identical dividers between them, no two adjacent
/// rules, and content delimited by the style's vertical line.
fn is_exact_unicode_grid(evidence: &GridEvidence) -> bool {
    let [first, .., last] = evidence.lines else {
        return false;
    };
    let (Some(top), Some(bottom)) = (first.kind.as_rule(), last.kind.as_rule()) else {
        return false;
    };
    let (top_style, divider_style, bottom_style, horizontal, vertical) =
        match top.text.chars().next() {
            Some('╭') => (['╭', '┬', '╮'], ['├', '┼', '┤'], ['╰', '┴', '╯'], '─', '│'),
            Some('┌') => (['┌', '┬', '┐'], ['├', '┼', '┤'], ['└', '┴', '┘'], '─', '│'),
            Some('┏') => (['┏', '┳', '┓'], ['┣', '╋', '┫'], ['┗', '┻', '┛'], '━', '┃'),
            Some('╔') => (['╔', '╦', '╗'], ['╠', '╬', '╣'], ['╚', '╩', '╝'], '═', '║'),
            _ => return false,
        };
    let render = |[left, junction, right]: [char; 3]| {
        let runs: Vec<_> = evidence
            .widths
            .iter()
            .map(|&width| horizontal.to_string().repeat(width))
            .collect();
        format!("{left}{}{right}", runs.join(&junction.to_string()))
    };
    let divider = render(divider_style);
    let interior = &evidence.lines[1..evidence.lines.len() - 1];
    evidence.delimiter == vertical
        && top.text == render(top_style)
        && bottom.text == render(bottom_style)
        && interior
            .iter()
            .filter_map(|line| line.kind.as_rule())
            .all(|rule| rule.text == divider)
        && !evidence
            .lines
            .windows(2)
            .any(|pair| pair[0].kind.is_rule() && pair[1].kind.is_rule())
}

#[cfg(test)]
mod tests {
    use super::super::line::classify_line;
    use super::*;

    fn block(text: &str) -> Vec<TableLine<'_>> {
        text.lines()
            .map(|raw| TableLine {
                raw,
                kind: classify_line(raw).unwrap_or_else(|| panic!("not a table line: {raw}")),
            })
            .collect()
    }

    fn auto(text: &str) -> Result<(), Fallback> {
        auto_grouping(&block(text), true)
    }

    fn conservative(text: &str) -> Result<(), Fallback> {
        conservative_grouping(&block(text), true)
    }

    const PADDED: &str =
        "┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ x │ 1 │\n│ y │ 2 │\n├───┼───┤\n│ z │ 3 │\n└───┴───┘";
    const COLLAPSED: &str = "┌─────┬─────┐\n│ A │ B │\n├─────┼─────┤\n│ x │ 1 │\n│ y │ 2 │\n├─────┼─────┤\n│ z │ 3 │\n└─────┴─────┘";

    #[test]
    fn auto_groups_consistent_padded_and_collapsed_tables() {
        assert_eq!(auto(PADDED), Ok(()));
        assert_eq!(auto(COLLAPSED), Ok(()));
        assert_eq!(
            auto("+---+---+\n| A | B |\n+---+---+\n| x | 1 |\n| y | 2 |\n+---+---+\n| z | 3 |"),
            Ok(())
        );
    }

    #[test]
    fn auto_reports_why_it_falls_back() {
        assert_eq!(
            auto("┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ x │ 1 │\n│ y │ 2 │\n└───┴───┘"),
            Err(Fallback::NoBodyDividers)
        );
        assert_eq!(
            auto("┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ x │ 1 │\n├───┼───\n│ z │ 3 │\n└───┴───┘"),
            Err(Fallback::UnmeasurableRule)
        );
        assert_eq!(
            auto("┌───┬───┐\n│ A │ B │\n├────┼──┤\n│ x │ 1 │\n├───┼───┤\n│ z │ 3 │\n└───┴───┘"),
            Err(Fallback::RuleWidthsDiffer)
        );
        assert_eq!(
            auto("┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ x │ 1 │\n├───┼───┤\n│ z │\n└───┴───┘"),
            Err(Fallback::InconsistentColumns)
        );
        assert_eq!(
            auto(
                "┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ x │ 1 │\n│ y │ 2 │\n│ │ 3 │\n├───┼───┤\n│ z │ 4 │\n└───┴───┘"
            ),
            Err(Fallback::MixedSection)
        );
    }

    #[test]
    fn conservative_requires_an_exact_grid_with_lost_padding() {
        assert_eq!(conservative(COLLAPSED), Ok(()));
        assert_eq!(conservative(PADDED), Err(Fallback::NoLostPadding));
        assert_eq!(
            conservative(&COLLAPSED.replace("└─────┴─────┘", "╚═════╩═════╝")),
            Err(Fallback::NotExactUnicodeGrid)
        );
        assert_eq!(
            conservative(&COLLAPSED.replace("┌─────┬─────┐\n", "")),
            Err(Fallback::NotExactUnicodeGrid)
        );
    }
}
