# Contributing to DayPlan

Thank you for your interest in DayPlan! Contributions, bug reports, and documentation improvements are welcome.

## Licensing

DayPlan's first-party code is source-available under the **PolyForm Noncommercial License 1.0.0** (see [`LICENSE`](LICENSE) and [`NOTICE`](NOTICE)). By submitting a contribution, you agree that it may be reviewed and incorporated consistent with the repository's existing license and third-party notices ([`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md)). No separate CLA is required.

## Before opening a PR

1. Keep changes small, focused, and scoped to a single issue or feature.
2. Follow the repository engineering invariants: pure `dayplan-core` (no I/O or clock reads), reusable `byos-storage`, no `unsafe`, no `unwrap`/`expect`/`panic` outside tests, strict TypeScript, conditional writes only, and no secrets in code or logs.
3. Run the checks locally:
   ```sh
   make check
   ```
4. Never commit real domains, personal filesystem paths, credentials, `.env` files, `.p8` keys, `credentials.json`, or personal task data. Use synthetic placeholders (`dayplan.example.com`, `storage.example.com`, `com.example.dayplan.web`).
5. Preserve third-party licenses and notices when adding dependencies; prefer minimal dependencies with default features disabled.

## Reporting bugs & requesting features

Use the issue templates under `.github/ISSUE_TEMPLATE/`. Please **do not** report security vulnerabilities in public issues — see [`SECURITY.md`](SECURITY.md).
