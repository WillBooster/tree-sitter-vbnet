//! This crate provides Visual Basic .NET language support for the [tree-sitter] parsing library.
//!
//! Use [`willbooster-tree-sitter`] in the range `>=56.0.0, <60.0.0` for the parser and the
//! configuration API's `SourceView`. Upstream Tree-sitter runtimes reject ABI `0x57420016`.
//!
//! Typically, you will use the [`LANGUAGE`] constant to add this language to a
//! tree-sitter [`Parser`], and then use the parser to parse some code:
//!
//! ```
//! let code = "Module Program\n    Sub Main()\n        Console.WriteLine(\"Hello\")\n    End Sub\nEnd Module\n";
//! let mut parser = tree_sitter::Parser::new();
//! let language = tree_sitter_vbnet::LANGUAGE;
//! parser
//!     .set_language(&language.into())
//!     .expect("Error loading VB.NET parser");
//! let tree = parser.parse(code).unwrap();
//! assert!(!tree.root_node().has_error());
//! ```
//!
//! [`Parser`]: https://docs.rs/willbooster-tree-sitter/59.0.0/tree_sitter/struct.Parser.html
//! [tree-sitter]: https://tree-sitter.github.io/
//! [`willbooster-tree-sitter`]: https://crates.io/crates/willbooster-tree-sitter

pub mod configuration;

use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_vbnet() -> *const ();
}

/// The tree-sitter [`LanguageFn`] for this grammar.
pub const LANGUAGE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_vbnet) };

/// The content of the [`node-types.json`] file for this grammar.
///
/// [`node-types.json`]: https://tree-sitter.github.io/tree-sitter/using-parsers/6-static-node-types
pub const NODE_TYPES: &str = include_str!("../../src/node-types.json");

#[cfg(test)]
mod tests {
    #[test]
    fn generated_abi_matches_the_documented_version() {
        assert_eq!(
            tree_sitter::Language::from(super::LANGUAGE).abi_version(),
            0x5742_0016,
            "Check the minimum Rust and npm runtime versions against the generated ABI"
        );
    }

    #[test]
    fn parses_crlf_line_endings() {
        parse_valid(
            "Module M\r\n    Sub Main()\r\n        Dim x = 1\r\n    End Sub\r\nEnd Module\r\n",
        );
    }

    #[test]
    fn parses_a_file_without_a_final_line_break() {
        parse_valid("Class C\n    Private x As Integer\nEnd Class");
    }

    fn parse_valid(source: &str) -> tree_sitter::Tree {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&super::LANGUAGE.into()).unwrap();
        let tree = parser.parse(source).unwrap();
        assert!(
            !tree.root_node().has_error(),
            "{source:?}: {}",
            tree.root_node().to_sexp()
        );
        tree
    }
}
