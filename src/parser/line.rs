//! Classification of input lines into table rules and content lines.
//!
//! Every input line is classified exactly once, by [`classify_line`]. All later
//! stages (block segmentation, row grouping, and cell collapsing) read the
//! resulting [`LineKind`] instead of parsing the text again, so two stages can
//! never disagree about what a line is.
//!
//! Rules are recognized leniently, so a damaged border still belongs to its
//! table, and measured strictly, so only a well-formed border provides column
//! widths that row grouping can trust. Both steps are private to this module and
//! run only through [`classify_line`].

/// One line of a table block: the raw input text and its classification.
pub(super) struct TableLine<'a> {
    /// The input line exactly as read, including its line terminator.
    pub raw: &'a str,
    pub kind: LineKind<'a>,
}

/// What a table line is.
pub(super) enum LineKind<'a> {
    /// A horizontal border or divider.
    Rule(Rule<'a>),
    /// A line of cells between outer cell delimiters.
    Content(Content<'a>),
}

impl LineKind<'_> {
    pub fn is_rule(&self) -> bool {
        matches!(self, Self::Rule(_))
    }

    pub fn as_rule(&self) -> Option<&Rule<'_>> {
        match self {
            Self::Rule(rule) => Some(rule),
            Self::Content(_) => None,
        }
    }

    pub fn as_content(&self) -> Option<&Content<'_>> {
        match self {
            Self::Content(content) => Some(content),
            Self::Rule(_) => None,
        }
    }
}

/// A line recognized as a table border, even when its geometry is damaged.
pub(super) struct Rule<'a> {
    /// The trimmed rule text, for checks that require an exact border style.
    pub text: &'a str,
    /// Trusted column widths, absent for damaged but recognizable borders.
    pub widths: Option<Vec<usize>>,
}

/// A content line split into cells.
pub(super) struct Content<'a> {
    /// The outer cell delimiter: `|`, `│`, `┃`, or `║`.
    pub delimiter: char,
    /// Untrimmed cell text between delimiters.
    pub cells: Vec<&'a str>,
}

impl Content<'_> {
    /// Whether the first cell holds only whitespace (a continuation candidate).
    pub fn first_cell_is_empty(&self) -> bool {
        self.cells[0].trim().is_empty()
    }

    /// Whether this is a Markdown table separator such as `| --- | :-: |`.
    pub fn is_markdown_separator(&self) -> bool {
        self.delimiter == '|'
            && self.cells.iter().all(|cell| {
                let rule = cell.trim().trim_matches(':');
                rule.len() >= 3 && rule.chars().all(|ch| ch == '-')
            })
    }
}

/// Classify one raw input line, or return `None` for text that is not part of a table.
///
/// A line that starts and ends with the same cell delimiter is content, even if it
/// looks like a rule (for example `|---+---|`). Other lines are rules if they consist
/// only of border characters.
pub(super) fn classify_line(raw: &str) -> Option<LineKind<'_>> {
    let text = raw.trim();
    if let Some(delimiter) = detect_cell_delimiter(text) {
        return Some(LineKind::Content(Content {
            delimiter,
            cells: split_cells(text, delimiter),
        }));
    }
    recognize_rule(text).then(|| {
        LineKind::Rule(Rule {
            text,
            widths: measure_rule(text),
        })
    })
}

/// Recognize border text leniently: any mix of corners, strokes, colons, and
/// whitespace with at least one corner and one stroke. Damaged rules pass.
fn recognize_rule(text: &str) -> bool {
    let mut has_corner = false;
    let mut has_stroke = false;
    for ch in text.chars().filter(|ch| !ch.is_whitespace()) {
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

/// Measure the column widths of a well-formed rule: end junctions on both sides
/// and non-empty stroke runs between junctions. Whitespace is ignored and
/// alignment colons count as strokes. Returns `None` for damaged rules.
///
/// Only [`classify_line`] calls this, after [`recognize_rule`] accepted the text.
fn measure_rule(text: &str) -> Option<Vec<usize>> {
    let mut chars = text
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

/// Map ASCII strokes, colons, and every Unicode border weight and dash style to
/// light single-line characters, keeping each junction's position and direction.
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

fn is_unicode_horizontal_stroke(ch: char) -> bool {
    matches!(ch, '─' | '━' | '═' | '╌' | '╍' | '┄' | '┅' | '┈' | '┉')
}

fn detect_cell_delimiter(text: &str) -> Option<char> {
    ['|', '│', '┃', '║'].into_iter().find(|delimiter| {
        text.starts_with(*delimiter) && text.ends_with(*delimiter) && text.chars().count() >= 2
    })
}

/// Split a content line into cells. For `|` tables, a backslash-escaped pipe stays
/// inside its cell. For Unicode tables, any vertical line character separates cells.
fn split_cells(text: &str, delimiter: char) -> Vec<&str> {
    let inner = &text[delimiter.len_utf8()..text.len() - delimiter.len_utf8()];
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rule_widths(line: &str) -> Option<Vec<usize>> {
        match classify_line(line) {
            Some(LineKind::Rule(rule)) => rule.widths,
            _ => panic!("not recognized as a rule: {line}"),
        }
    }

    #[test]
    fn recognized_rules_preserve_measured_geometry() {
        for (line, widths) in [
            ("+---+---+", vec![3, 3]),
            ("+ --- + --- +", vec![3, 3]),
            ("+:===+==:+", vec![4, 3]),
            ("┝━━━┿━━━━┥", vec![3, 4]),
            ("  ╔═══╦═══╗\n", vec![3, 3]),
        ] {
            assert_eq!(rule_widths(line), Some(widths), "{line}");
        }
    }

    #[test]
    fn damaged_rules_are_recognized_but_not_measured() {
        for line in ["+---+---", "├───┼───", "───┼───", "┌───", "---+"]
        {
            assert_eq!(rule_widths(line), None, "unexpected geometry: {line}");
        }
    }

    #[test]
    fn prose_is_not_a_table_line() {
        for line in ["---", "───", "│ - ║", "┌─oops─┐", "plain text", ""] {
            assert!(classify_line(line).is_none(), "classified prose: {line}");
        }
    }

    #[test]
    fn delimited_lines_are_content_even_when_they_look_like_rules() {
        let Some(LineKind::Content(content)) = classify_line("|---+---|\n") else {
            panic!("expected content");
        };
        assert_eq!(content.delimiter, '|');
        assert_eq!(content.cells, ["---+---"]);
    }

    #[test]
    fn content_cells_keep_escaped_pipes_and_split_unicode_verticals() {
        let Some(LineKind::Content(ascii)) = classify_line(r"| a \| b | c |") else {
            panic!("expected content");
        };
        assert_eq!(ascii.cells, [r" a \| b ", " c "]);
        let Some(LineKind::Content(unicode)) = classify_line("║ x │ y ║") else {
            panic!("expected content");
        };
        assert_eq!(unicode.delimiter, '║');
        assert_eq!(unicode.cells, [" x ", " y "]);
        assert!(!unicode.first_cell_is_empty());
    }
}
