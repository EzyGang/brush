//! Limits on recursion, so that no input can overflow the stack.

use std::cell::Cell;

/// How deep constructs that end up in a syntax tree can nest.
///
/// A tree is dropped recursively, which can't fail, so it must be shallow enough for that to fit in
/// [`RESERVED_STACK`]. Dropping takes up to 1,000 bytes for each level in a debug build.
pub(crate) const MAX_NESTING: u32 = 320;

/// How much of the stack to leave free for whatever runs without checking [`is_low`].
const RESERVED_STACK: usize = 512 * 1024;

thread_local! {
    static NESTING: Cell<u32> = const { Cell::new(0) };
    static LIMIT_REACHED: Cell<bool> = const { Cell::new(false) };
}

/// Returns whether too little of the current thread's stack is left to recurse any further.
///
/// Every function that can recurse as deep as a script makes it checks this, and fails if so.
#[must_use]
pub fn is_low() -> bool {
    remaining().is_some_and(|remaining| remaining < RESERVED_STACK)
}

/// Runs `recurse`, on more stack if too little is left for another step of a recursion that can't
/// fail and that [`MAX_NESTING`] bounds.
pub(crate) fn with_room<T>(recurse: impl FnOnce() -> T) -> T {
    with_at_least(RESERVED_STACK / 2, recurse)
}

#[cfg(not(target_family = "wasm"))]
fn with_at_least<T>(size: usize, work: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(size, 4 * RESERVED_STACK, work)
}

#[cfg(target_family = "wasm")]
fn with_at_least<T>(_size: usize, work: impl FnOnce() -> T) -> T {
    work()
}

#[cfg(not(target_family = "wasm"))]
fn remaining() -> Option<usize> {
    stacker::remaining_stack()
}

/// WASM has no way to tell where the stack ends.
#[cfg(target_family = "wasm")]
const fn remaining() -> Option<usize> {
    None
}

/// Runs `parse`, returning `None` if it reached a limit on recursion.
///
/// A grammar can only decline to match, and may go on to try an alternative. So once a rule
/// reaches a limit, every further [`enter`] declines too, and the outcome isn't used.
///
/// A parse that starts with little stack left gets more, so that a script that recurses fails for
/// that, when it runs the next command, and not for the nesting of an ordinary text.
pub(crate) fn within_limits<T>(parse: impl FnOnce() -> T) -> Option<T> {
    let enclosing = LIMIT_REACHED.replace(false);
    let outcome = with_at_least(2 * RESERVED_STACK, parse);
    let limit_reached = LIMIT_REACHED.replace(enclosing);
    (!limit_reached).then_some(outcome)
}

/// Enters a rule that can nest, for a grammar to call at `position`. If it matches, call [`leave`]
/// once the rule ends, whether or not it matched.
pub(crate) fn enter(position: usize) -> peg::RuleResult<()> {
    if NESTING.get() >= MAX_NESTING {
        exceed_limit();
        return peg::RuleResult::Failed;
    }
    let checked = check(position);
    if matches!(checked, peg::RuleResult::Matched(..)) {
        NESTING.set(NESTING.get() + 1);
    }
    checked
}

/// Leaves a rule that [`enter`] entered.
pub(crate) fn leave() {
    NESTING.set(NESTING.get() - 1);
}

/// Checks the stack alone, for a rule whose nesting nothing walks recursively later.
pub(crate) fn check(position: usize) -> peg::RuleResult<()> {
    if is_low() {
        exceed_limit();
    }
    if LIMIT_REACHED.get() {
        return peg::RuleResult::Failed;
    }
    peg::RuleResult::Matched(position, ())
}

/// Makes the parse that [`within_limits`] runs fail.
pub(crate) fn exceed_limit() {
    LIMIT_REACHED.set(true);
}
