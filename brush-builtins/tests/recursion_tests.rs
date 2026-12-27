//! Tests that a script that recurses gets an error before it overflows the stack.

#![cfg(test)]
#![allow(clippy::unwrap_used)]

use brush_builtins::{BuiltinSet, ShellBuilderExt as _};
use brush_core::{SourceInfo, openfiles};

/// Runs `script` and then `next` in the same shell, on a stack of the given size. Returns the exit
/// status of both.
fn run(script: &str, next: &str, stack_mib: usize) -> (u8, u8) {
    let run = async {
        let mut shell = brush_core::Shell::builder()
            .default_builtins(BuiltinSet::BashMode)
            .build()
            .await
            .unwrap();
        let mut params = shell.default_exec_params();
        params.set_fd(2, openfiles::null().unwrap());
        let source_info = SourceInfo::default();
        let result = shell.run_string(script, &source_info, &params).await;
        let status = result.unwrap().exit_code.into();
        let result = shell.run_string(next, &source_info, &params).await;
        (status, result.unwrap().exit_code.into())
    };
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(stack_mib * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut runtime = tokio::runtime::Builder::new_current_thread();
                runtime.enable_all().build().unwrap().block_on(run)
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

#[test]
fn endless_recursion_is_an_error() {
    for script in [
        "f() { f; }; f; n=late",
        "a() { b; }; b() { a; }; a; n=late",
        "f() { if :; then for i in 1; do case x in x) f;; esac; done; fi; }; f; n=late",
        "f() { eval f; }; f; n=late",
        "x='eval \"$x\"'; eval \"$x\"; n=late",
        "x=x; echo $((x)); n=late",
        "a[0]='a[a[0]]'; [[ a[0] -eq 1 ]]; n=late",
        "FUNCNEST=5; f() { f; }; f; n=late",
        "f() { ( f ); }; f",
        "f() { (( ++n )); trap f ERR; false; }; f; trap - ERR; unset n; false",
    ] {
        // The error ends the script, and the shell can still be used.
        assert_eq!(run(script, "[[ -z $n ]]", 4), (1, 0), "{script}");
    }
}

#[test]
fn a_script_that_sources_itself_is_an_error() {
    let dir = env!("CARGO_TARGET_TMPDIR");
    let script =
        format!("cd '{dir}'; echo '. ./recursive.sh; n=late' > recursive.sh; . ./recursive.sh");
    assert_eq!(run(&script, "[[ -z $n ]]", 4), (1, 0));
}

#[test]
fn funcnest_allows_as_many_levels_as_it_says() {
    let script = "f() { n=$1; (( $1 == 5 )) || f $(( $1 + 1 )); }; FUNCNEST=5; f 1";
    assert_eq!(run(script, "[[ $n == 5 ]]", 8), (0, 0));

    // As in bash, zero is no limit, and neither is something that isn't a number.
    for value in ["0", "none"] {
        let script = script.replace("FUNCNEST=5", &format!("FUNCNEST={value}"));
        assert_eq!(run(&script, "[[ $n == 5 ]]", 8), (0, 0));
    }
}

#[test]
fn recursion_of_a_thousand_levels_works() {
    let script = "f() { if [ $1 -gt 0 ]; then f $(($1 - 1)); else n=end; fi; }; f 1000";
    assert_eq!(run(script, "[[ $n == end ]]", 96), (0, 0));
}

#[test]
fn long_flat_expressions_work() {
    let script = format!("n=$((1{}))", " + 1".repeat(20_000));
    assert_eq!(run(&script, "[[ $n == 20001 ]]", 4), (0, 0));
}
