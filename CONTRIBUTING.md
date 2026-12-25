# Contributing to HybridMC-RS

Thank you for your interest in contributing to HybridMC-RS! This document provides guidelines for contributing.

## Code of Conduct

- Be respectful and inclusive
- Provide constructive feedback
- Help others learn and grow
- Report issues respectfully

## Getting Started

### Prerequisites

- Rust 1.91+ (or later)
- Cargo
- Git

### Setup

```bash
git clone https://github.com/xDuckxc/Minecraft-rust-core-server.git
cd rust-server-core
cargo build
cargo test --workspace
```

## Development Workflow

### 1. Create a Branch

```bash
git checkout -b feature/your-feature-name
```

### 2. Make Changes

- Follow Rust naming conventions
- Use data-driven design patterns where applicable
- Add tests for new functionality
- Keep functions focused and small

### 3. Test Your Changes

```bash
cargo test --workspace
cargo clippy --all
cargo fmt
```

### 4. Commit

```bash
git commit -m "Brief description of changes

Detailed explanation if needed.
Mention any related issues."
```

### 5. Push & Create PR

```bash
git push origin feature/your-feature-name
# Create pull request on GitHub
```

## Code Standards

### Style Guide

- Use `cargo fmt` before committing
- Follow Clippy recommendations: `cargo clippy`
- Use meaningful variable names
- Add documentation for public items

### Example Module

```rust
//! Module description
//! 
//! This module handles X functionality with Y features.

use std::collections::HashMap;

/// Main component
#[repr(u8)]
#[derive(Debug, Clone, Copy)]
pub enum MyEnum {
    Variant1 = 0,
    Variant2 = 1,
}

/// Parameters for MyEnum
#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub value: u32,
    pub enabled: bool,
}

impl MyEnum {
    const PARAMS: &[Params] = &[
        Params { value: 100, enabled: true },
        Params { value: 200, enabled: false },
    ];

    pub fn params(self) -> &'static Params {
        &Self::PARAMS[self as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_functionality() {
        let e = MyEnum::Variant1;
        assert_eq!(e.params().value, 100);
    }
}
```

### Testing Requirements

- Write tests for all new features
- Aim for >90% coverage
- Test edge cases
- Use descriptive test names

```rust
#[test]
fn test_calculation_with_zero() {
    let result = calculate(0);
    assert_eq!(result, 0);
}

#[test]
fn test_calculation_with_negative() {
    let result = calculate(-5);
    assert!(result.is_ok());
}
```

## Project Structure

```
crates/
├── mc_protocol/      Protocol layer (don't modify without consensus)
├── mc_world/         Terrain, mobs, redstone
├── mc_jvm_bridge/    Java interop
├── mc_server/        Main server binary
└── mc_plugin_patcher Plugin system
```

## Adding Features

### New Phase

If adding a new phase/feature:

1. Create a new module in appropriate crate
2. Follow existing patterns (data-driven design)
3. Add 10+ tests
4. Document thoroughly
5. Update README.md
6. Update CHANGELOG.md

### Bugfix

For bug fixes:

1. Add a test that reproduces the bug
2. Fix the bug
3. Verify test passes
4. Write clear commit message explaining fix

### Optimization

For performance improvements:

1. Benchmark before/after: `cargo bench` (if benchmarks exist)
2. Document performance gain
3. Ensure no unsafe code
4. Update relevant tests

## Documentation

### Inline Comments

```rust
// Use for single-line clarifications
/// Use for public API documentation
//! Use for module-level documentation
```

### Examples

```rust
/// Calculates the double of a number.
///
/// # Examples
///
/// ```
/// assert_eq!(double(5), 10);
/// ```
pub fn double(n: i32) -> i32 {
    n * 2
}
```

## Pull Request Process

1. **Title:** Clear, concise description
2. **Description:** Explain what and why
3. **Testing:** Show test results
4. **Breaking Changes:** Clearly mark if any
5. **Reviewers:** Request review from maintainers

### PR Checklist

- [ ] Code follows style guidelines
- [ ] Tests added/updated
- [ ] All tests pass: `cargo test --workspace`
- [ ] No clippy warnings: `cargo clippy`
- [ ] Code formatted: `cargo fmt`
- [ ] Documentation updated
- [ ] Commit messages are clear

## Areas for Contribution

### High Priority

- Phase 5.2: Bytecode remapping (ASM integration)
- Phase 8: Hostile mob AI
- Performance optimizations
- Bug fixes

### Medium Priority

- Additional biome types
- More mob variety
- Entity physics improvements
- Plugin compatibility enhancements

### Low Priority

- Documentation improvements
- Code cleanup
- Test expansion
- Example projects

## Reporting Issues

When reporting issues:

1. **Use clear title:** Describe the problem
2. **Provide context:** OS, Rust version, steps to reproduce
3. **Include error message:** Full error output
4. **Suggest fix:** If possible

```markdown
## Description
Brief description of the issue

## Steps to Reproduce
1. Step 1
2. Step 2
3. Step 3

## Expected Behavior
What should happen

## Actual Behavior
What actually happens

## Environment
- OS: [Windows/Mac/Linux]
- Rust: [version from `rustc --version`]
- Cargo: [version from `cargo --version`]
```

## Commit Message Guidelines

```
Type: Brief description (50 chars max)

Detailed explanation if needed. Wrap at 72 characters.
Explain the problem you're solving, not how.

Fixes #123
Relates to #456
```

### Types

- `feat:` New feature
- `fix:` Bug fix
- `perf:` Performance improvement
- `refactor:` Code refactoring
- `test:` Test additions/changes
- `docs:` Documentation changes
- `style:` Formatting/style changes

## Questions?

- Check existing issues/PRs
- Read RELEASE_NOTES.md
- Review README.md
- Ask in pull request discussion

## Recognition

Contributors are recognized in:
- Pull request acknowledgment
- Future release notes
- Project contributors list

---

**Thank you for contributing to HybridMC-RS! 🚀**
