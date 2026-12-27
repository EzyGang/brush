//! Tests that no input makes the parser, or whatever uses its syntax trees, overflow the stack.

#![cfg(test)]
#![allow(clippy::unwrap_used)]

use brush_parser::{ParseError, ParserOptions, WordParseError, arithmetic, ast, pattern, word};

#[allow(
    clippy::unwrap_in_result,
    reason = "only the parser is expected to fail"
)]
fn parse(text: &str) -> Result<ast::Program, ParseError> {
    let options = ParserOptions::default();
    let tokens = brush_parser::uncached_tokenize_str(text, &options.tokenizer_options()).unwrap();
    brush_parser::parse_tokens(&tokens, &options)
}

fn nest(before: &str, middle: &str, after: &str, depth: usize) -> String {
    [&before.repeat(depth), middle, &after.repeat(depth)].concat()
}

/// Runs `work` on a stack of the given size.
fn with_stack<T: Send>(kib: usize, work: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        let builder = std::thread::Builder::new().stack_size(kib * 1024);
        builder.spawn_scoped(scope, work).unwrap().join().unwrap()
    })
}

const COMPOUND_COMMANDS: &[(&str, &str)] = &[
    ("{ ", "; }"),
    ("( ", " )"),
    ("if :; then ", "; fi"),
    ("while :; do ", "; done"),
    ("for i in a; do ", "; done"),
    ("case a in a) ", ";; esac"),
    ("f() { ", "; }"),
    ("coproc ", ""),
    (": <( ", " )"),
];

#[test]
fn deep_commands_are_an_error() {
    let commands = COMPOUND_COMMANDS
        .iter()
        .map(|(before, after)| nest(before, ":", after, 2_000));
    let tests = [("( ", " )"), ("! ", ""), ("a || ", "")]
        .iter()
        .map(|(before, after)| format!("[[ {} ]]", nest(before, "a", after, 2_000)));
    for text in commands.chain(tests) {
        let result = parse(&text);
        assert!(
            matches!(result, Err(ParseError::NestedTooDeeply)),
            "{text:.30}"
        );
    }

    // The error doesn't outlast the parse.
    assert!(parse(&nest("{ ", ":", "; }", 20)).is_ok());
}

#[test]
fn an_accepted_tree_can_be_used_on_a_small_stack() {
    for (before, after) in COMPOUND_COMMANDS {
        let text = nest(before, ":", after, 300);
        let program = with_stack(64 * 1024, || parse(&text)).unwrap();
        with_stack(768, move || {
            let copy = program.clone();
            drop(program);
            drop(copy);
        });
    }

    // Displaying the others indents each level, which takes seconds.
    let text = nest("coproc ", ":", "", 300);
    let program = with_stack(64 * 1024, || parse(&text)).unwrap();
    assert_eq!(with_stack(384, || program.to_string()), text);
}

#[test]
fn deep_words_are_an_error() {
    let options = ParserOptions::default();
    let braces = nest("{a,", "b", "}", 2_000);
    assert!(matches!(
        word::parse_brace_expansions(&braces, &options),
        Err(WordParseError::NestedTooDeeply)
    ));
    let index = format!("${{{}}}", nest("a[", "0", "]", 20_000));
    assert!(matches!(
        word::parse(&index, &options),
        Err(WordParseError::NestedTooDeeply)
    ));
    let glob = nest("@(", "a", ")", 20_000);
    assert!(matches!(
        pattern::pattern_to_regex_str(&glob, true),
        Err(WordParseError::NestedTooDeeply)
    ));
}

#[test]
fn deep_arithmetic_is_an_error() {
    for (before, after) in [
        ("(", ")"),
        ("a[", "]"),
        ("- ", ""),
        ("!", ""),
        ("a = ", ""),
        ("1 ** ", ""),
        ("1 ? ", " : 0"),
        ("0 ? 0 : ", ""),
    ] {
        let result = arithmetic::parse(&nest(before, "1", after, 20_000));
        assert!(
            matches!(result, Err(WordParseError::NestedTooDeeply)),
            "{before}"
        );
    }
}

#[test]
fn a_long_sum_parses() {
    let text = nest("1 + ", "1", "", 50_000);
    assert_eq!(arithmetic::parse(&text).unwrap().to_string(), text);
}

#[test]
fn nested_indexes_do_not_take_exponential_time() {
    let text = nest("a[", "0", "]", 100);
    assert_eq!(arithmetic::parse(&text).unwrap().to_string(), text);
}

#[test]
fn deep_test_arguments_are_an_error() {
    let result = brush_parser::test_command::parse(&vec!["!"; 20_000]);
    assert!(result.is_err());
}
