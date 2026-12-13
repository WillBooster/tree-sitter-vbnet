//! Visual Basic source as written or selected with a set of conditional compilation constants.

mod directive;
mod expression;
mod lexer;
mod lexical;
mod operator;
mod value;
#[cfg(all(feature = "web", target_arch = "wasm32", target_os = "unknown"))]
mod web;

use directive::{Directive, Kind, Line};
use expression::{RESERVED, evaluate};
use lexer::{Lexer, Spanned, Token, fold, is_newline};
use lexical::LexicalState;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};
use tree_sitter::SourceView;
use value::Value;

#[derive(Debug)]
pub struct Projection<'a> {
    pub view: SourceView<'a>,
    /// Active `#Const` directives to restore when compiling a selected program.
    pub definitions: Vec<Range<usize>>,
    pub branches: Vec<Branch>,
    /// Constant names read while selecting a build, including file-local names, each in its first spelling.
    pub tested_symbols: HashSet<String>,
    /// Names read before an active `#Const` overrides them, spelled as configured or else as first read.
    pub external_symbols: HashSet<String>,
}

#[derive(Debug)]
#[cfg_attr(
    all(feature = "web", target_arch = "wasm32", target_os = "unknown"),
    derive(serde::Serialize)
)]
pub struct Branch {
    /// Index of the `#If` branch in the same group.
    pub group: usize,
    /// The original directive, including continued lines and excluding the final line terminator.
    pub directive: Range<usize>,
    /// Original condition without the directive keywords, `Then` or a trailing comment.
    pub condition: Option<Range<usize>>,
    /// Up to the start of the next alternative or closing directive.
    pub body: Range<usize>,
    pub active: bool,
}

struct Group {
    parent_active: bool,
    taken: bool,
    branch: usize,
    first: usize,
}

/// Select a build, including one with no constants.
pub fn project<'a>(source: &'a str, definitions: &[&str]) -> Result<Projection<'a>, String> {
    select(source, Some(definitions))
}

/// Pass `None` for the written file or `Some(&[])` for a build that defines no constants.
/// Each definition is `NAME` (`True`) or `NAME=VALUE`, as in `vbc -define:` or `DefineConstants`,
/// where `VALUE` is a constant expression such as `False`, `2` or `"Debug"` that can read earlier
/// definitions. A later definition of the same name replaces an earlier one. Names ignore case.
/// Parsing `&projection.view` retains the original UTF-8 byte positions in either case.
/// Use the written view for round trips. It has no build metadata.
pub fn select<'a>(source: &'a str, definitions: Option<&[&str]>) -> Result<Projection<'a>, String> {
    let (mut projection, excluded) = scan(source, definitions)?;
    if let Some(excluded) = excluded {
        projection.view = SourceView::selected(source, excluded)
            .map_err(|index| format!("Invalid exclusion at index {index}"))?;
    }
    Ok(projection)
}

type Selection<'a> = (Projection<'a>, Option<Vec<Range<usize>>>);

fn scan<'a>(source: &'a str, definitions: Option<&[&str]>) -> Result<Selection<'a>, String> {
    let projection = Projection {
        view: SourceView::written(source),
        definitions: Vec::new(),
        branches: Vec::new(),
        tested_symbols: HashSet::new(),
        external_symbols: HashSet::new(),
    };
    let Some(definitions) = definitions else {
        return Ok((projection, None));
    };
    let mut scanner = Scanner {
        projection,
        configured: configure(definitions)?,
        local: HashMap::new(),
        tested: HashMap::new(),
        external: HashMap::new(),
        groups: Vec::new(),
        excluded: Vec::new(),
    };
    scanner.run(source)?;
    let Scanner {
        mut projection,
        tested,
        external,
        excluded,
        ..
    } = scanner;
    projection.tested_symbols = tested.into_values().collect();
    projection.external_symbols = external.into_values().collect();
    Ok((projection, Some(excluded)))
}

/// Folded name to its configured spelling and value.
type Constants = HashMap<String, (String, Value)>;

fn configure(definitions: &[&str]) -> Result<Constants, String> {
    let mut constants = Constants::new();
    for definition in definitions {
        let (name, value) = configured(definition, &constants)
            .map_err(|error| format!("{error} in definition {definition:?}"))?;
        constants.insert(fold(&name), (name, value));
    }
    Ok(constants)
}

fn configured(definition: &str, constants: &Constants) -> Result<(String, Value), String> {
    let (name, value) = definition
        .split_once('=')
        .map_or((definition, None), |(name, value)| (name, Some(value)));
    let name = constant_name(&tokens(name)?)?;
    let value = match value {
        None => Value::Boolean(true),
        Some(text) => evaluate(&tokens(text)?, &mut |name| {
            constants
                .get(&fold(name))
                .map_or(Value::Nothing, |(_, value)| value.clone())
        })?,
    };
    Ok((name, value))
}

fn tokens(text: &str) -> Result<Vec<Spanned>, String> {
    let mut lexer = Lexer::new(text, 0);
    let mut tokens = Vec::new();
    while let Some(token) = lexer.next()? {
        tokens.push(token);
    }
    if lexer.offset < text.len() {
        return Err("Unexpected comment or line break".into());
    }
    Ok(tokens)
}

fn constant_name(tokens: &[Spanned]) -> Result<String, String> {
    match tokens {
        [
            Spanned {
                token: Token::Word { name, bracketed },
                ..
            },
        ] if *bracketed || !RESERVED.contains(&fold(name).as_str()) => Ok(name.clone()),
        _ => Err("Expected a constant name".into()),
    }
}

struct Scanner<'a> {
    projection: Projection<'a>,
    configured: Constants,
    local: HashMap<String, Value>,
    /// Folded names to the spelling reported in the projection.
    tested: HashMap<String, String>,
    external: HashMap<String, String>,
    groups: Vec<Group>,
    excluded: Vec<Range<usize>>,
}

impl Scanner<'_> {
    fn run(&mut self, source: &str) -> Result<(), String> {
        let mut lexical = LexicalState::default();
        let mut active = true;
        let mut offset = 0;
        while offset < source.len() {
            let (line, end) = line_at(source, offset);
            let kind = if directive::is_hash(line) && (!active || lexical.in_code()) {
                directive::read(source, offset)
                    .map_err(|error| format!("{error} at byte {offset}"))?
            } else {
                Line::Code
            };
            match kind {
                Line::Conditional(directive) => {
                    active = self
                        .process(active, &directive)
                        .map_err(|error| format!("{error} at byte {offset}"))?;
                    self.record_directive(source, &directive, active);
                    offset = directive.next;
                    continue;
                }
                Line::Code if active => lexical.consume(line),
                _ => (),
            }
            if !active && !line.is_empty() {
                self.excluded.push(offset..offset + line.len());
            }
            offset = end;
        }
        if !self.groups.is_empty() {
            return Err("Missing #End If".into());
        }
        if !lexical.is_closed() {
            return Err("Unterminated string literal".into());
        }
        Ok(())
    }

    fn process(&mut self, active: bool, directive: &Directive) -> Result<bool, String> {
        let kind = directive.kind;
        if kind == Kind::Const {
            if active {
                self.define(&directive.tokens)?;
            }
            return Ok(active);
        }
        let index = self.projection.branches.len();
        if kind == Kind::If {
            self.groups.push(Group {
                parent_active: active,
                taken: false,
                branch: index,
                first: index,
            });
        } else {
            let group = self
                .groups
                .last()
                .ok_or_else(|| format!("Unexpected {kind}"))?;
            self.projection.branches[group.branch].body.end = directive.extent.start;
            if kind == Kind::EndIf {
                return Ok(self.groups.pop().unwrap().parent_active);
            }
            if self.projection.branches[group.branch].condition.is_none() {
                return Err(format!("Unexpected {kind} after #Else"));
            }
        }
        let group = self.groups.last().unwrap();
        let (parent_active, taken, first) = (group.parent_active, group.taken, group.first);
        let selected =
            parent_active && !taken && (kind == Kind::Else || self.condition(&directive.tokens)?);
        let group = self.groups.last_mut().unwrap();
        group.branch = index;
        group.taken |= selected;
        let condition = (kind != Kind::Else).then(|| {
            directive.tokens.first().unwrap().range.start
                ..directive.tokens.last().unwrap().range.end
        });
        self.projection.branches.push(Branch {
            group: first,
            directive: directive.extent.clone(),
            condition,
            body: directive.next..self.projection.view.source().len(),
            active: selected,
        });
        Ok(selected)
    }

    fn condition(&mut self, tokens: &[Spanned]) -> Result<bool, String> {
        evaluate(tokens, &mut |name| self.read(name))?.truth()
    }

    fn define(&mut self, tokens: &[Spanned]) -> Result<(), String> {
        let [name, equals, expression @ ..] = tokens else {
            return Err("Expected #Const name = value".into());
        };
        if equals.token != Token::Punctuation("=") {
            return Err("Expected '=' after the constant name".into());
        }
        let name = constant_name(std::slice::from_ref(name))?;
        let value = evaluate(expression, &mut |name| self.read(name))?;
        self.local.insert(fold(&name), value);
        Ok(())
    }

    fn read(&mut self, name: &str) -> Value {
        let key = fold(name);
        self.tested
            .entry(key.clone())
            .or_insert_with(|| name.to_owned());
        if let Some(value) = self.local.get(&key) {
            return value.clone();
        }
        let configured = self.configured.get(&key);
        self.external
            .entry(key)
            .or_insert_with(|| configured.map_or(name, |(spelling, _)| spelling).to_owned());
        configured.map_or(Value::Nothing, |(_, value)| value.clone())
    }

    /// Masks each physical line of a directive, keeping line terminators.
    fn record_directive(&mut self, source: &str, directive: &Directive, active: bool) {
        if active && directive.kind == Kind::Const {
            self.projection.definitions.push(directive.extent.clone());
        }
        let mut offset = directive.extent.start;
        while offset < directive.next {
            let (line, end) = line_at(source, offset);
            if !line.is_empty() {
                self.excluded.push(offset..offset + line.len());
            }
            offset = end;
        }
    }
}

fn line_at(source: &str, start: usize) -> (&str, usize) {
    let text = &source[start..];
    let Some((i, newline)) = text.char_indices().find(|&(_, c)| is_newline(c)) else {
        return (text, source.len());
    };
    let width = newline.len_utf8() + usize::from(text[i..].starts_with("\r\n"));
    (&text[..i], start + i + width)
}

#[cfg(test)]
mod tests {
    use super::{project, select};
    use tree_sitter::{Parser, Tree};

    fn parse(view: &tree_sitter::SourceView) -> Tree {
        let mut parser = Parser::new();
        parser.set_language(&crate::LANGUAGE.into()).unwrap();
        let tree = parser.parse(view).unwrap();
        assert!(
            !tree.root_node().has_error(),
            "{}",
            tree.root_node().to_sexp()
        );
        tree
    }

    #[test]
    fn selected_builds_keep_original_positions_across_line_terminators() {
        let source = concat!(
            "#Const LOCAL = LEVEL > 1 ' note\r\nModule M\u{85}",
            "#If DEBUG _\r\n  AndAlso LOCAL Then\u{2028}    Dim a = 1\r\n",
            "#Else If CONFIG = \"Release\"\u{2029}    Dim b = 2 ' \"\n",
            "#Else\n    Dim c = 3\n#End If\nEnd Module\n",
        );
        let written = select(source, None).unwrap();
        assert_eq!(written.view.code(), source);
        assert!(written.view.excluded().is_none());
        assert!(written.branches.is_empty());

        for (definitions, expected, row) in [
            (&["DEBUG", "level=2"][..], "1", 4),
            (&["CONFIG=\"Release\"", "DEBUG=False"][..], "2", 6),
            (&[][..], "3", 8),
        ] {
            let build = select(source, Some(definitions)).unwrap();
            assert_eq!(build.view.code().len(), source.len());
            let tree = parse(&build.view);
            let root = tree.root_node();
            let start = source.find(&format!("= {expected}")).unwrap() + 2;
            let literal = root
                .named_descendant_for_byte_range(start, start + 1)
                .unwrap();
            assert_eq!(literal.kind(), "integer_literal");
            assert_eq!(&source[literal.byte_range()], expected);
            assert_eq!(build.view.line_index().point(start).unwrap().row, row);
            let [first, second, last] = build.branches.as_slice() else {
                panic!()
            };
            assert_eq!(
                &source[first.directive.clone()],
                "#If DEBUG _\r\n  AndAlso LOCAL Then"
            );
            assert_eq!(
                &source[first.condition.clone().unwrap()],
                "DEBUG _\r\n  AndAlso LOCAL"
            );
            assert_eq!(
                &source[second.condition.clone().unwrap()],
                "CONFIG = \"Release\""
            );
            assert!(last.condition.is_none());
            assert!(
                [first.group, second.group, last.group]
                    .iter()
                    .all(|&g| g == 0)
            );
            let active: Vec<_> = build.branches.iter().filter(|b| b.active).collect();
            assert_eq!(active.len(), 1);
            assert!(source[active[0].body.clone()].contains(expected));
            assert_eq!(
                &source[build.definitions[0].clone()],
                "#Const LOCAL = LEVEL > 1 ' note"
            );
        }
    }

    #[test]
    fn constants_carry_values_and_apply_in_source_order() {
        let source = concat!(
            "#If TARGET = \"exe\" OrElse Not Debug Then\n#Const Mode = 1\n#Else\n#Const MODE = 2\n#End If\n",
            "#If mode = 1 AndAlso VERSION >= 16.9 And If(MISSING, \"\") = \"\" Then\nClass A\nEnd Class\n#End If\n",
        );
        let build = project(source, &["target=\"exe\"", "VERSION=CInt(16.4) + 1"]).unwrap();
        assert_eq!(build.view.code().trim(), "Class A\nEnd Class");
        assert_eq!(
            build.external_symbols,
            ["target", "Debug", "VERSION", "MISSING"]
                .map(String::from)
                .into()
        );
        assert!(build.tested_symbols.contains("mode"));
        assert_eq!(build.definitions.len(), 1);

        let other = project(source, &["DEBUG=-1", "VERSION=17"]).unwrap();
        assert!(!other.branches[2].active);
        assert!(other.external_symbols.contains("VERSION"));
        assert!(!other.external_symbols.contains("mode"));
    }

    #[test]
    fn directive_text_inside_strings_and_comments_stays_code() {
        let source = "Module M\n    Dim s = \"' \"\"\n#If X Then\n\"\n    Dim t = $\"{1}\n#End If\n\" ' \"\nEnd Module\n";
        let build = project(source, &[]).unwrap();
        assert!(build.branches.is_empty());
        assert_eq!(build.view.code(), source);
        parse(&build.view);
    }

    #[test]
    fn unsupported_or_invalid_input_is_an_error() {
        for (source, definitions) in [
            ("#If 1.5D Then\n#End If\n", &[][..]),
            ("#If CONFIG Then\n#End If\n", &["CONFIG=\"Debug\""][..]),
            ("#If 1 & 2 = 12 Then\n#End If\n", &[][..]),
            ("#If A\n#EndIf\n", &[][..]),
            ("#If A\n", &[][..]),
            ("#If False\n#Else\n#ElseIf True\n#End If\n", &[][..]),
            ("Dim s = \"\n#If A\n", &[][..]),
            ("", &["Then"][..]),
            ("", &["A=1D"][..]),
        ] {
            assert!(
                project(source, definitions).is_err(),
                "{source:?} {definitions:?}"
            );
        }
    }
}

