use std::{fs, path::Path};

use table_md::{
    Options, RowMode, SoftWrap, convert, convert_with_options, convert_with_soft_wrap,
    parse_ascii_table,
};

#[test]
fn converts_ascii_table_with_unseparated_body_rows() {
    let input = "+------+-------+\n| Name | Value |\n+------+-------+\n| A    | 1     |\n| B    | 2     |\n+------+-------+";
    let result = convert(input);
    assert_eq!(
        result.markdown,
        "| Name | Value |\n| --- | --- |\n| A | 1 |\n| B | 2 |"
    );
    assert_eq!(result.table_count, 1);
    assert_eq!(result.row_count, 2);
    assert_eq!(result.column_count, 2);
    assert!(result.warnings.is_empty());
}

#[test]
fn converts_unicode_border_styles() {
    let cases = [
        "┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ 1 │ 2 │\n└───┴───┘",
        "┏━━━┳━━━┓\n┃ A ┃ B ┃\n┣━━━╋━━━┫\n┃ 1 ┃ 2 ┃\n┗━━━┻━━━┛",
        "╔═══╦═══╗\n║ A ║ B ║\n╠═══╬═══╣\n║ 1 ║ 2 ║\n╚═══╩═══╝",
        "╭───┬───╮\n│ A │ B │\n├───┼───┤\n│ 1 │ 2 │\n╰───┴───╯",
        "╔═══╤═══╗\n║ A ║ B ║\n╟───┼───╢\n║ 1 ║ 2 ║\n╚═══╧═══╝",
        "┌┄┄┄┬┄┄┄┐\n│ A │ B │\n├╌╌╌┼╌╌╌┤\n│ 1 │ 2 │\n└┈┈┈┴┈┈┈┘",
    ];
    for input in cases {
        let result = convert(input);
        assert_eq!(
            result.markdown, "| A | B |\n| --- | --- |\n| 1 | 2 |",
            "{input}"
        );
        assert_eq!(result.row_count, 1);
    }
}

#[test]
fn preserves_unicode_cell_content_and_accepts_indentation() {
    let input = "  ┌────┬────┐\n  │ 행성 │ 분류 │\n  ├────┼────┤\n  │ ① 지구 │ 암석형 · 생명체 🌍 │\n  └────┴────┘";
    assert_eq!(
        convert(input).markdown,
        "| 행성 | 분류 |\n| --- | --- |\n| ① 지구 | 암석형 · 생명체 🌍 |"
    );
}

#[test]
fn generates_headers_for_each_table() {
    let input = "│ A │ 1 │\n\n│ B │ 2 │";
    let result = parse_ascii_table(input, false);
    assert_eq!(
        result.markdown,
        "| Column 1 | Column 2 |\n| --- | --- |\n| A | 1 |\n\n| Column 1 | Column 2 |\n| --- | --- |\n| B | 2 |"
    );
    assert_eq!(result.table_count, 2);
    assert_eq!(result.row_count, 2);
}

#[test]
fn joins_blank_first_cell_continuations() {
    let input = "+------+-------+\n| Name | Notes |\n+------+-------+\n| A    | one   |\n|      | two   |\n+------+-------+";
    assert_eq!(
        convert(input).markdown,
        "| Name | Notes |\n| --- | --- |\n| A | one<br>two |"
    );
}

#[test]
fn conversion_fixtures_match_expected_outputs() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut inputs: Vec<_> = fs::read_dir(&directory)
        .expect("failed to read fixture directory")
        .map(|entry| entry.expect("failed to read fixture entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "in"))
        .collect();
    inputs.sort();
    assert!(!inputs.is_empty(), "no input fixtures found");

    for path in inputs {
        let case = path.display();
        let input = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {case}: {error}"));
        let expected_path = path.with_extension("out");
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", expected_path.display()));
        let warnings_path = path.with_extension("warnings");
        let warnings = match fs::read_to_string(&warnings_path) {
            Ok(warnings) => warnings,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => panic!("failed to read {}: {error}", warnings_path.display()),
        };
        let result = convert(&input);
        assert_eq!(result.markdown, expected, "{case}");
        assert_eq!(
            result.table_count, 1,
            "{case}: fixtures must contain one table"
        );
        let rows =
            expected.lines().count().checked_sub(2).unwrap_or_else(|| {
                panic!("{case}: expected a header and separator before body rows")
            });
        assert_eq!(result.row_count, rows, "{case}");
        assert_eq!(
            result.warnings,
            warnings.lines().collect::<Vec<_>>(),
            "{case}"
        );
    }
}

#[test]
fn space_wrap_preserves_literal_markup_and_omits_empty_fragments() {
    let input = include_str!("fixtures/conservative-literal-markup.in");
    for row_mode in [RowMode::Auto, RowMode::Conservative] {
        let result = convert_with_soft_wrap(
            input,
            Options {
                row_mode,
                ..Options::default()
            },
            SoftWrap::Space,
        );
        assert_eq!(
            result.markdown,
            include_str!("fixtures/options/literal-markup-space.out"),
            "{row_mode:?}"
        );
        assert_eq!(result.row_count, 2, "{row_mode:?}");
        assert!(result.warnings.is_empty(), "{row_mode:?}");
    }
}

#[test]
fn conservative_override_preserves_grid_fallbacks_and_wrap_options() {
    for (input, expected, space_expected, warnings) in [
        (
            include_str!("fixtures/conservative-aligned-rows.in"),
            include_str!("fixtures/conservative-aligned-rows.out"),
            include_str!("fixtures/conservative-aligned-rows.out"),
            &[][..],
        ),
        (
            include_str!("fixtures/conservative-literal-markup.in"),
            include_str!("fixtures/conservative-literal-markup.out"),
            include_str!("fixtures/options/literal-markup-space.out"),
            &[][..],
        ),
        (
            include_str!("fixtures/conservative-square-valid.in"),
            include_str!("fixtures/conservative-square-valid.out"),
            include_str!("fixtures/options/square-valid-space.out"),
            &[][..],
        ),
        (
            include_str!("fixtures/conservative-square-mismatched-divider.in"),
            include_str!("fixtures/conservative-square-mismatched-divider.out"),
            include_str!("fixtures/conservative-square-mismatched-divider.out"),
            &[][..],
        ),
        (
            include_str!("fixtures/conservative-square-ragged-row.in"),
            include_str!("fixtures/conservative-square-ragged-row.out"),
            include_str!("fixtures/conservative-square-ragged-row.out"),
            &["Row 4 has 1 columns; padded to 2."][..],
        ),
    ] {
        for (wrap, expected) in [
            (SoftWrap::LineBreak, expected),
            (SoftWrap::Space, space_expected),
        ] {
            let result = convert_with_soft_wrap(
                input,
                Options {
                    row_mode: RowMode::Conservative,
                    ..Options::default()
                },
                wrap,
            );
            assert_eq!(result.markdown, expected, "{wrap:?}: {input}");
            assert_eq!(result.table_count, 1, "{wrap:?}: {input}");
            let rows = expected.lines().count().checked_sub(2).unwrap_or_else(|| {
                panic!("{wrap:?}: {input}: expected a header and separator before body rows")
            });
            assert_eq!(result.row_count, rows, "{wrap:?}: {input}");
            assert_eq!(result.warnings.as_slice(), warnings, "{wrap:?}: {input}");
        }
    }
}

#[test]
fn damaged_rules_preserve_one_table_in_every_row_mode() {
    for input in [
        include_str!("fixtures/damaged-ascii-rule.in"),
        include_str!("fixtures/damaged-unicode-rule.in"),
        include_str!("fixtures/damaged-rule-no-outer-junctions.in"),
    ] {
        for row_mode in [
            RowMode::Auto,
            RowMode::Conservative,
            RowMode::SingleLine,
            RowMode::Multiline,
        ] {
            let result = convert_with_options(
                input,
                Options {
                    row_mode,
                    ..Options::default()
                },
            );
            let expected = if row_mode == RowMode::Multiline {
                "| A | B |\n| --- | --- |\n| x<br>y | 1<br>2 |\n| z | 3 |\n"
            } else {
                "| A | B |\n| --- | --- |\n| x | 1 |\n| y | 2 |\n| z | 3 |\n"
            };
            assert_eq!(result.markdown, expected, "{row_mode:?}: {input}");
            assert_eq!(result.table_count, 1, "{row_mode:?}: {input}");
            assert_eq!(
                result.row_count,
                expected.lines().count() - 2,
                "{row_mode:?}: {input}"
            );
            assert!(result.warnings.is_empty(), "{row_mode:?}: {input}");
        }
    }
}

#[test]
fn auto_mode_joins_rule_separated_ascii_rows_unless_single_line_is_requested() {
    let input = "+---+---+\n| A | B |\n+---+---+\n| first | one |\n| part | two |\n+---+---+\n| next | three |\n+---+---+";
    for (row_mode, expected, row_count) in [
        (
            RowMode::Auto,
            "| A | B |\n| --- | --- |\n| first<br>part | one<br>two |\n| next | three |",
            2,
        ),
        (
            RowMode::SingleLine,
            "| A | B |\n| --- | --- |\n| first | one |\n| part | two |\n| next | three |",
            3,
        ),
    ] {
        let result = convert_with_options(
            input,
            Options {
                row_mode,
                ..Options::default()
            },
        );
        assert_eq!(result.markdown, expected, "{row_mode:?}");
        assert_eq!(result.row_count, row_count);
        assert!(result.warnings.is_empty());
    }
}

#[test]
fn auto_mode_detects_row_separators_without_a_header() {
    let input =
        "+---+---+\n| first | one |\n| part | two |\n+---+---+\n| next | three |\n+---+---+";
    let result = parse_ascii_table(input, false);
    assert_eq!(
        result.markdown,
        "| Column 1 | Column 2 |\n| --- | --- |\n| first<br>part | one<br>two |\n| next | three |"
    );
    assert_eq!(result.row_count, 2);
    assert!(result.warnings.is_empty());
}

#[test]
fn auto_mode_keeps_unseparated_rows_without_a_header() {
    let input = "+---+---+\n| first | one |\n| next | two |\n+---+---+";
    let result = parse_ascii_table(input, false);
    assert_eq!(
        result.markdown,
        "| Column 1 | Column 2 |\n| --- | --- |\n| first | one |\n| next | two |"
    );
    assert_eq!(result.row_count, 2);
}

#[test]
fn conservative_mode_measures_collapsed_cells_by_display_width() {
    let options = Options {
        row_mode: RowMode::Conservative,
        ..Options::default()
    };
    let cases = [
        (
            "┌─────┬─────┐\n│ A   │ B   │\n├─────┼─────┤\n│ 漢 │ 字 │\n│ 語 │ 文 │\n├─────┼─────┤\n│ x   │ y   │\n└─────┴─────┘",
            "| A | B |\n| --- | --- |\n| 漢 語 | 字 文 |\n| x | y |",
            2,
        ),
        (
            "┌────┬────┐\n│ A  │ B  │\n├────┼────┤\n│ e\u{301} │ a\u{301} │\n│ o\u{301} │ u\u{301} │\n├────┼────┤\n│ x  │ y  │\n└────┴────┘",
            "| A | B |\n| --- | --- |\n| e\u{301} o\u{301} | a\u{301} u\u{301} |\n| x | y |",
            2,
        ),
        (
            "┌────┬────┐\n│ A  │ B  │\n├────┼────┤\n│ 漢 │ 字 │\n│ 語 │ 文 │\n├────┼────┤\n│ x  │ y  │\n└────┴────┘",
            "| A | B |\n| --- | --- |\n| 漢 | 字 |\n| 語 | 文 |\n| x | y |",
            3,
        ),
    ];

    for (input, expected, row_count) in cases {
        let result = convert_with_soft_wrap(input, options, SoftWrap::Space);
        assert_eq!(result.markdown, expected);
        assert_eq!(result.row_count, row_count);
        assert!(result.warnings.is_empty());
    }
}

#[test]
fn auto_mode_groups_padded_wide_characters() {
    let input = "┌────┬────┐\n│ A  │ B  │\n├────┼────┤\n│ 漢 │ 字 │\n│ 語 │ 文 │\n├────┼────┤\n│ x  │ y  │\n└────┴────┘";
    let result = convert(input);
    assert_eq!(result.row_count, 2);
    assert_eq!(
        result.markdown,
        "| A | B |\n| --- | --- |\n| 漢<br>語 | 字<br>文 |\n| x | y |"
    );
    assert!(result.warnings.is_empty());
}

#[test]
fn multiline_option_joins_nonempty_first_cells_between_rules() {
    let input = "┌───┬───┐\n│ Name │ Notes │\n├───┼───┤\n│ first │ one │\n│ second │ two │\n├───┼───┤\n│ next │ three │\n└───┴───┘";
    let result = convert_with_options(
        input,
        Options {
            row_mode: RowMode::Multiline,
            ..Options::default()
        },
    );
    assert_eq!(
        result.markdown,
        "| Name | Notes |\n| --- | --- |\n| first<br>second | one<br>two |\n| next | three |"
    );
    assert_eq!(result.row_count, 2);
}

#[test]
fn borderless_lines_are_separate_rows_even_with_multiline() {
    let input = "│ A │ B │\n│ 1 │ 2 │\n│ 3 │ 4 │";
    for row_mode in [
        RowMode::Auto,
        RowMode::SingleLine,
        RowMode::Multiline,
        RowMode::Conservative,
    ] {
        let result = convert_with_options(
            input,
            Options {
                row_mode,
                ..Options::default()
            },
        );
        assert_eq!(
            result.markdown,
            "| A | B |\n| --- | --- |\n| 1 | 2 |\n| 3 | 4 |"
        );
    }
}

#[test]
fn preserves_empty_edge_columns_and_empty_rows() {
    let input = "+---+---+---+\n|| Header ||\n+---+---+---+\n|| Value ||\n+---+---+---+\n||||\n+---+---+---+";
    let result = convert(input);
    assert_eq!(
        result.markdown,
        "|  | Header |  |\n| --- | --- | --- |\n|  | Value |  |\n|  |  |  |"
    );
    assert_eq!(result.column_count, 3);
    assert_eq!(result.row_count, 2);
}

#[test]
fn escapes_literal_pipes_in_unicode_cells() {
    let input = "│ Name │ Regex │\n│ A │ x | y │";
    assert_eq!(
        convert(input).markdown,
        "| Name | Regex |\n| --- | --- |\n| A | x \\| y |"
    );
}

#[test]
fn preserves_escaped_pipes_and_does_not_treat_them_as_columns() {
    let input = r"| Name | Regex |
| A | x \| y |";
    assert_eq!(
        convert(input).markdown,
        "| Name | Regex |\n| --- | --- |\n| A | x \\| y |"
    );
    let unicode = "│ Name │ Regex │\n│ A │ x \\| y │";
    assert_eq!(convert(unicode).markdown, convert(input).markdown);
}

#[test]
fn escapes_pipes_after_even_number_of_backslashes() {
    let input = "│ Header │\n│ x \\\\| y │";
    assert_eq!(
        convert(input).markdown,
        "| Header |\n| --- |\n| x \\\\\\| y |"
    );
}

#[test]
fn pads_ragged_rows_and_reports_warning() {
    let result = convert("│ A │ B │\n│ 1 │\n│ 2 │ 3 │ 4 │");
    assert_eq!(
        result.markdown,
        "| A | B |  |\n| --- | --- | --- |\n| 1 |  |  |\n| 2 | 3 | 4 |"
    );
    assert_eq!(result.column_count, 3);
    assert_eq!(result.warnings.len(), 2);
    assert_eq!(result.warnings[0], "Row 1 has 2 columns; padded to 3.");
    assert_eq!(result.warnings[1], "Row 2 has 1 columns; padded to 3.");
}

#[test]
fn preserves_surrounding_text_whitespace_and_newlines() {
    let input = "\n# Title  \n\n\n│ A │ B │\n│ 1 │ 2 │\n\nText with trailing spaces  \n\n";
    assert_eq!(
        convert(input).markdown,
        "\n# Title  \n\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\nText with trailing spaces  \n\n"
    );
}

#[test]
fn counts_multiple_tables_of_different_widths() {
    let result = convert("│ A │\n│ 1 │\n\nSecond:\n│ X │ Y │\n│ 2 │ 3 │");
    assert_eq!(result.table_count, 2);
    assert_eq!(result.column_count, 2);
    assert_eq!(result.row_count, 2);
    assert_eq!(
        result.markdown,
        "| A |\n| --- |\n| 1 |\n\nSecond:\n| X | Y |\n| --- | --- |\n| 2 | 3 |"
    );
}

#[test]
fn separates_adjacent_boxed_tables() {
    let input = "┌───┐\n│ A │\n│ 1 │\n└───┘\n┌───┐\n│ B │\n│ 2 │\n└───┘";
    let result = convert(input);
    assert_eq!(result.table_count, 2);
    assert_eq!(
        result.markdown,
        "| A |\n| --- |\n| 1 |\n\n| B |\n| --- |\n| 2 |"
    );
}

#[test]
fn leaves_existing_markdown_tables_unchanged() {
    let input = "| Name | Value |\n| :--- | ---: |\n| A | 1 |\n";
    let result = convert(input);
    assert_eq!(result.markdown, input);
    assert_eq!(result.table_count, 0);
}

#[test]
fn conversion_is_idempotent() {
    let first = convert("│ Name │ Value │\n│ A │ 1 │");
    assert_eq!(convert(&first.markdown).markdown, first.markdown);
}

#[test]
fn leaves_plain_text_and_rule_only_blocks_unchanged() {
    for input in ["Some text  \n\n", "┌───┐\n└───┘\n", "---\n", "+---+\n"] {
        let result = convert(input);
        assert_eq!(result.markdown, input);
        assert_eq!(result.table_count, 0);
        assert_eq!(result.warnings.len(), 1);
    }
}

#[test]
fn empty_input_does_not_warn() {
    for input in ["", "\n", "  \n\n"] {
        let result = convert(input);
        assert_eq!(result.markdown, input);
        assert!(result.warnings.is_empty());
    }
}

#[test]
fn accepts_crlf_and_single_column_tables() {
    let result = convert("┌───┐\r\n│ H │\r\n├───┤\r\n│ V │\r\n└───┘\r\n");
    assert_eq!(result.markdown, "| H |\n| --- |\n| V |\n");
    assert_eq!(result.column_count, 1);
}

#[test]
fn header_only_table_warns() {
    let result = convert("│ A │ B │");
    assert_eq!(result.markdown, "| A | B |\n| --- | --- |");
    assert_eq!(result.row_count, 0);
    assert_eq!(result.warnings, ["Only a header row was found."]);
}

#[test]
fn dash_only_unicode_cells_are_not_horizontal_rules() {
    let input = "┌───┐\n│ Header │\n├───┤\n│ - │\n│ = │\n│ ─ │\n│ --- │\n└───┘";
    let result = convert(input);
    assert_eq!(
        result.markdown,
        "| Header |\n| --- |\n| - |\n| = |\n| ─ |\n| --- |"
    );
    assert_eq!(result.row_count, 4);
}

#[test]
fn dash_only_ascii_data_does_not_disable_box_conversion() {
    let result = convert("+-----+\n| Header |\n+-----+\n| --- |\n+-----+");
    assert_eq!(result.markdown, "| Header |\n| --- |\n| --- |");
    assert_eq!(result.table_count, 1);
}

#[test]
fn converts_box_after_existing_markdown_without_blank_line() {
    let input = "| A |\n| --- |\n| 1 |\n┌───┐\n│ B │\n│ 2 │\n└───┘";
    let result = convert(input);
    assert_eq!(
        result.markdown,
        "| A |\n| --- |\n| 1 |\n| B |\n| --- |\n| 2 |"
    );
    assert_eq!(result.table_count, 1);
}

#[test]
fn converts_mixed_vertical_border_styles() {
    let input = "╔═══╤═══╗\n║ A │ B ║\n╟───┼───╢\n║ 1 │ 2 ║\n╚═══╧═══╝";
    assert_eq!(
        convert(input).markdown,
        "| A | B |\n| --- | --- |\n| 1 | 2 |"
    );
}

#[test]
fn single_line_mode_preserves_empty_first_cell_rows() {
    let input = "+---+---+\n| A | B |\n+---+---+\n| 1 | 2 |\n|   | 3 |\n|   |   |\n+---+---+";
    let result = convert_with_options(
        input,
        Options {
            row_mode: RowMode::SingleLine,
            ..Options::default()
        },
    );
    assert_eq!(
        result.markdown,
        "| A | B |\n| --- | --- |\n| 1 | 2 |\n|  | 3 |\n|  |  |"
    );
    assert_eq!(result.row_count, 3);
}

#[test]
fn multiline_mode_preserves_blank_fragments_and_cell_alignment() {
    let input = "┌───┬───┐\n│ A │ B │\n├───┼───┤\n│ a │ 1 │\n│   │ 2 │\n│ b │   │\n└───┴───┘";
    let result = convert_with_options(
        input,
        Options {
            row_mode: RowMode::Multiline,
            ..Options::default()
        },
    );
    assert_eq!(
        result.markdown,
        "| A | B |\n| --- | --- |\n| a<br><br>b | 1<br>2<br> |"
    );
}

#[test]
fn prose_ending_in_pipe_does_not_cause_extra_blank_lines() {
    let result = convert("│ A │\n│ 1 │\nprose|\n│ B │\n│ 2 │");
    assert_eq!(
        result.markdown,
        "| A |\n| --- |\n| 1 |\nprose|\n| B |\n| --- |\n| 2 |"
    );
}

#[test]
fn malformed_outer_delimiters_pass_through_unchanged() {
    for line in [
        "│ missing end",
        "missing start │",
        "│ mismatched ║",
        "┃ mismatched │",
        "| mismatched │",
        "│ mismatched |",
        "│ - ║",
        "┃ ─ │",
        "| missing end",
        "missing start |",
        "╎ unsupported ╎",
        "┆ unsupported ┆",
    ] {
        let input = format!("Before  \r\n{line}\r\nAfter  ");
        let result = convert(&input);
        assert_eq!(result.markdown, input, "{line:?}");
        assert_eq!(result.table_count, 0, "{line:?}");
        assert_eq!(result.warnings.len(), 1, "{line:?}");
    }
}

#[test]
fn unusual_rule_like_text_is_not_consumed_next_to_valid_rows() {
    for line in ["───", "━━━", "═══", "┄┄┄", "╱──╲", "│ - ║", "┌─oops─┐"]
    {
        let input = format!("{line}\n│ Header │\n│ Value │\n{line}");
        let result = convert(&input);
        assert_eq!(
            result.markdown,
            format!("{line}\n| Header |\n| --- |\n| Value |\n{line}"),
            "{line:?}"
        );
        assert_eq!(result.table_count, 1, "{line:?}");
        assert_eq!(result.row_count, 1, "{line:?}");
        assert!(result.warnings.is_empty(), "{line:?}");
    }
}

#[test]
fn single_delimiters_and_isolated_box_glyphs_are_preserved() {
    for input in ["│", "┃", "║", "|", "┌", "┼", "╳", "+", "-", "="] {
        let result = convert(input);
        assert_eq!(result.markdown, input);
        assert_eq!(result.table_count, 0);
        assert_eq!(result.column_count, 0);
    }
}

#[test]
fn paired_delimiters_represent_one_empty_cell_without_panicking() {
    for delimiter in ['│', '┃', '║', '|'] {
        let input = format!("{delimiter}{delimiter}");
        let result = convert(&input);
        assert_eq!(result.markdown, "|  |\n| --- |");
        assert_eq!(result.table_count, 1);
        assert_eq!(result.column_count, 1);
        assert_eq!(result.row_count, 0);
        assert_eq!(result.warnings, ["Only a header row was found."]);
    }
}

#[test]
fn incomplete_boxes_still_convert_recognized_rows() {
    for input in [
        "┌───┐\n│ H │\n│ V │",
        "│ H │\n│ V │\n└───┘",
        "┌───┐\n│ H │\n├───┤\n│ V │",
        "+---+\n| H |\n| V |",
    ] {
        let result = convert(input);
        assert_eq!(result.markdown, "| H |\n| --- |\n| V |", "{input:?}");
        assert_eq!(result.table_count, 1);
        assert_eq!(result.row_count, 1);
        assert!(result.warnings.is_empty());
    }
}

#[test]
fn malformed_line_between_tables_is_preserved_with_surrounding_prose() {
    let input = "Before\n│ H │\n│ A │\n│ - ║\n│ J │\n│ B │\nAfter";
    let result = convert(input);
    assert_eq!(
        result.markdown,
        "Before\n| H |\n| --- |\n| A |\n│ - ║\n| J |\n| --- |\n| B |\nAfter"
    );
    assert_eq!(result.table_count, 2);
    assert_eq!(result.row_count, 2);
    assert!(result.warnings.is_empty());
}

#[test]
fn box_drawing_content_inside_cells_remains_data() {
    let input = "│ Header │\n│ ┌─┬─┐ │\n│ ╱ ╲ ╳ │\n│ ┼ ╬ ┿ │";
    let result = convert(input);
    assert_eq!(
        result.markdown,
        "| Header |\n| --- |\n| ┌─┬─┐ |\n| ╱ ╲ ╳ |\n| ┼ ╬ ┿ |"
    );
    assert_eq!(result.row_count, 3);
    assert!(result.warnings.is_empty());
}

#[test]
fn differing_supported_row_delimiters_and_widths_are_handled() {
    let result = convert("│ A │ B │\n┃ 1 ┃\n║ 2 │ 3 ┃ 4 ║");
    assert_eq!(
        result.markdown,
        "| A | B |  |\n| --- | --- | --- |\n| 1 |  |  |\n| 2 | 3 | 4 |"
    );
    assert_eq!(result.column_count, 3);
    assert_eq!(result.row_count, 2);
    assert_eq!(
        result.warnings,
        [
            "Row 1 has 2 columns; padded to 3.",
            "Row 2 has 1 columns; padded to 3.",
        ]
    );
}

#[test]
fn malformed_border_only_blocks_are_preserved() {
    for input in [
        "┌───\n└───",
        "╔═══╗\n╚═══╝",
        "+---\n---+",
        "┌───┐\n├───┤\n└───┘",
    ] {
        let result = convert(input);
        assert_eq!(result.markdown, input);
        assert_eq!(result.table_count, 0);
        assert_eq!(result.row_count, 0);
    }
}
