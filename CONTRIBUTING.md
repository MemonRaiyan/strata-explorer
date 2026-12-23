# Contributing to Strata Explorer

Thank you for your interest in improving Strata Explorer!

## Getting Started

1. Fork and clone the repository.
2. Make sure you have Rust (`stable-x86_64-pc-windows-msvc`) and Visual Studio C++ Build Tools installed.
3. Run the test suite:
   ```bat
   cargo test
   ```
4. Run locally:
   ```bat
   cargo run --release
   ```

## Good First Contributions

- Adding rare file extensions and accurate MIME types in `src/file_types.rs`
- Adding new binary magic-byte signatures in `src/magic.rs`
- Improving importance/risk classification heuristics in `src/classifier.rs` (with unit tests!)
- UI/UX refinements for accessibility, keyboard navigation, and Windows integration
- Reporting edge cases with unusual filenames, network drives, or permissions

## Pull Request Guidelines

- Keep PRs focused, lightweight, and warning-free (`cargo test` and `cargo build --release` should pass with **0 warnings**).
- Avoid adding heavy dependencies unless clearly justified — keeping the binary small and startup instant is a core goal.
- Add unit tests for changes to classification, magic-byte sniffing, search parsing, or sorting logic.
- Include a short note (or screenshot) describing any UI changes.

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
