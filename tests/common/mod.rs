//! Fixture discovery shared by the library and CLI test runners.
//!
//! Layout under `tests/fixtures/`:
//!
//! - `<name>.in` is an input; `<name>.out` is its expected output with default
//!   options, and the optional `<name>.warnings` lists expected warnings, one per line.
//! - `options/<variant>/<name>.out` (and optional `.warnings`) is the expected
//!   output of `<name>.in` with the options that the `<variant>` directory names.
//!   Each runner maps variant names to options.

// Each test crate compiles this module separately and uses only part of it.
#![allow(dead_code)]

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// One expected conversion of an input fixture.
pub struct Fixture {
    /// The path of the expected output, for assertion messages.
    pub case: String,
    pub input: String,
    pub expected: String,
    pub warnings: Vec<String>,
}

impl Fixture {
    /// The number of body rows in the expected single-table output.
    pub fn expected_row_count(&self) -> usize {
        self.expected
            .lines()
            .count()
            .checked_sub(2)
            .unwrap_or_else(|| {
                panic!(
                    "{}: expected a header and separator before body rows",
                    self.case
                )
            })
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Sorted paths in `directory` with the given extension.
fn files_with_extension(directory: &Path, extension: &str) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", directory.display()))
        .map(|entry| entry.expect("failed to read fixture entry").path())
        .filter(|path| path.extension().is_some_and(|found| found == extension))
        .collect();
    paths.sort();
    paths
}

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()))
}

/// Read the optional warnings file next to `expected_path`.
fn read_warnings(expected_path: &Path) -> Vec<String> {
    let path = expected_path.with_extension("warnings");
    match fs::read_to_string(&path) {
        Ok(warnings) => warnings.lines().map(str::to_owned).collect(),
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    }
}

fn load(input_path: &Path, expected_path: &Path) -> Fixture {
    Fixture {
        case: expected_path.display().to_string(),
        input: read(input_path),
        expected: read(expected_path),
        warnings: read_warnings(expected_path),
    }
}

/// Every input fixture with its default-options expectation.
pub fn default_fixtures() -> Vec<Fixture> {
    let directory = fixture_dir();
    let fixtures: Vec<_> = files_with_extension(&directory, "in")
        .iter()
        .map(|input| load(input, &input.with_extension("out")))
        .collect();
    assert!(!fixtures.is_empty(), "no input fixtures found");
    fixtures
}

/// Every option-variant expectation, paired with its variant directory name.
pub fn variant_fixtures() -> Vec<(String, Fixture)> {
    let directory = fixture_dir();
    let mut variants: Vec<_> = fs::read_dir(directory.join("options"))
        .expect("failed to read fixture options directory")
        .map(|entry| entry.expect("failed to read fixture entry").path())
        .filter(|path| path.is_dir())
        .collect();
    variants.sort();
    let fixtures: Vec<_> = variants
        .iter()
        .flat_map(|variant| {
            let name = variant.file_name().unwrap().to_string_lossy().into_owned();
            let outputs = files_with_extension(variant, "out");
            // An empty directory would never reach the runner's variant-name check.
            assert!(
                !outputs.is_empty(),
                "no .out fixtures in {}",
                variant.display()
            );
            outputs.into_iter().map({
                let directory = &directory;
                move |expected| {
                    let input = directory
                        .join(expected.file_name().unwrap())
                        .with_extension("in");
                    (name.clone(), load(&input, &expected))
                }
            })
        })
        .collect();
    assert!(!fixtures.is_empty(), "no option-variant fixtures found");
    fixtures
}
