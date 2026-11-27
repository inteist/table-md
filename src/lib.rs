mod parser;

pub use parser::{
    Options, ParsedTable, RowMode, SoftWrap, convert, convert_with_options, convert_with_soft_wrap,
    parse_ascii_table,
};
