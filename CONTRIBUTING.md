# Contributing to Umi

Thank you for your interest in contributing to **Umi**. Contributions of all sizes are welcome—bug reports, hardware testing, documentation, translations, and code.

---

## Ways to Contribute

- **Bug Reports** — Include your Umi version (`umictl version`), GPU and driver, installation method, and clear reproduction steps.
- **Hardware Testing** — Real-world DRM/KMS feedback (multi-monitor setups, hybrid GPUs, touchpads, Fn media keys, battery/brightness) is especially valuable.
- **Documentation** — Keep docs clear, concise, and written in professional English.
- **Code** — Focused, well-tested pull requests that respect Umi's performance budgets.

---

## Development Setup

```bash
# Build the entire workspace
cargo build --release --workspace

# Run the test suite
cargo test --release --workspace

# Launch Umi in a nested window
target/release/umi --windowed
```

---

## Engineering Standards

Before submitting a pull request:

1. **Respect Performance Budgets** — Review [docs/SPEC.md](docs/SPEC.md). Idle CPU must remain at 0%, compositor frame work ≤ 1 ms, and private memory within budget.
2. **Never Block the Event Loop** — Offload disk I/O, D-Bus calls, and encoding to background worker threads.
3. **Zero Warnings** — Ensure `cargo build --release --workspace` compiles cleanly with zero warnings.
4. **Focused Commits** — Keep changes scoped to one logical task. Explain *what* changed and *how* it was verified.
5. **English First** — Write commit messages, documentation, and new code comments in clear English.

---

## License

By contributing to Umi, you agree that your contributions are licensed under **GPL-3.0-or-later**.
