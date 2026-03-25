---
name: review-rust
description: Rust specific technical review priorities
---

# Rust Technical Review Checklist

## Ownership & Borrowing Design
- Verify that ownership boundaries align with logical resource responsibilities, not just compiler appeasement.
- Check for unnecessary `clone()` calls that mask ownership design issues—consider restructuring data flow instead.
- Evaluate whether `Rc`/`Arc` usage is justified or if lifetimes could express the relationship more precisely.
- Look for `'static` lifetime bounds that are overly restrictive when a generic lifetime would suffice.
- Review struct designs for appropriate lifetime relationships—nested references should have clear semantic meaning.
- Check for "lifetime parameter explosion" that suggests the data model needs restructuring.

## Error Handling Architecture
- Verify error types carry sufficient context for debugging (file paths, indices, operation descriptions).
- Check that error conversions via `From`/`Into` preserve causal information rather than discarding it.
- Look for `unwrap()`/`expect()` in library code—these should be `?` with proper error propagation.
- Evaluate whether custom error types vs. `thiserror`/`anyhow` is the right choice for the crate's position in the dependency graph.
- Review `Result` return types for consistency—similar operations should return similar error types.
- Check for error handling that silently swallows errors (e.g., `let _ = fallible_op()`).

## API Design & Type Safety
- Verify that invalid states are unrepresentable—prefer enums over booleans, newtypes over primitives.
- Check for "stringly-typed" APIs that should use enums or dedicated types.
- Review public API surfaces for appropriate use of:
    - `#[must_use]` on types/functions where ignoring the result is likely a bug
    - `#[non_exhaustive]` on public enums/structs for forward compatibility
    - Sealed traits for extension prevention where appropriate
- Evaluate builder patterns for required vs. optional fields—compile-time enforcement is preferred over runtime panics.
- Look for `pub` visibility that should be `pub(crate)` or more restrictive.
- Check that trait bounds are minimal—don't require `Clone` if you never clone.

## Concurrency & Synchronization
- Verify that `Send`/`Sync` bounds are intentionally chosen, not accidentally derived.
- Check for potential deadlocks in lock ordering—document and enforce consistent acquisition order.
- Review `Mutex`/`RwLock` granularity—neither too coarse (contention) nor too fine (complexity/deadlock risk).
- Look for `Arc<Mutex<T>>` patterns that might be better served by channels or lock-free structures.
- Evaluate async code for:
    - Holding locks across `.await` points (can cause deadlocks)
    - Blocking operations in async contexts (use `spawn_blocking`)
    - Appropriate `Send` bounds on futures for multi-threaded executors
- Check for race conditions in "check-then-act" patterns even with safe Rust (logical races, not data races).

## Unsafe Code Review
- Verify every `unsafe` block has a `// SAFETY:` comment explaining why invariants are upheld.
- Check that unsafe abstractions expose a safe API—unsafety should not leak to callers.
- Review pointer arithmetic for off-by-one errors and alignment requirements.
- Verify that raw pointer lifetimes are actually valid for their entire usage span.
- Look for undefined behavior risks:
    - Creating references to uninitialized or invalid memory
    - Violating aliasing rules (multiple `&mut` to same location)
    - Integer overflow in pointer offset calculations
    - Transmuting between types with different validity invariants
- Check FFI boundaries for correct `repr(C)`, null pointer handling, and ownership transfer semantics.

## Performance & Allocation Patterns
- Review hot paths for unnecessary allocations—consider `&str` over `String`, `&[T]` over `Vec<T>` in parameters.
- Check for appropriate use of `Cow<'_, T>` when ownership is conditionally needed.
- Look for iterator chains that should use `collect::<Result<Vec<_>, _>>()` instead of collecting then checking.
- Verify that `#[inline]` is used judiciously—only on small, hot, cross-crate functions.
- Review large structs for appropriate `Box`ing to reduce stack usage and move costs.
- Check for `format!()` in hot paths that could use pre-allocated buffers or `write!()`.

## Macro Hygiene & Metaprogramming
- Verify procedural macros produce hygienic code that doesn't capture unintended identifiers.
- Check that macro-generated code has appropriate spans for error messages.
- Review `macro_rules!` for proper use of `$crate::` to ensure correct path resolution.
- Look for derive macros that generate inefficient implementations for specific types.
- Verify that macros fail gracefully with clear compile errors, not cryptic downstream failures.
- Check that macros don't inadvertently evaluate arguments multiple times.

## Testing & Correctness
- Verify that `#[cfg(test)]` modules don't accidentally test private implementation details that create brittle tests.
- Check for appropriate use of `proptest`/`quickcheck` for invariant-heavy code.
- Review `assert!` vs `debug_assert!`—expensive invariant checks should only run in debug builds.
- Look for tests that depend on unspecified behavior (HashMap iteration order, thread scheduling).
- Verify that `Drop` implementations are tested, especially for unsafe code.
- Check for missing edge case tests: empty collections, zero values, maximum values, unicode boundaries.

---

**Apply these checks rigorously. No compromises on performance or correctness.**
