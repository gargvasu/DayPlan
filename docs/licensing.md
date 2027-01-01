# Licensing

DayPlan's first-party code is **source-available** and free for permitted non-commercial use under the
**PolyForm Noncommercial License 1.0.0** (`PolyForm-Noncommercial-1.0.0`). It is **not** OSI-approved
open-source software because it restricts commercial exploitation.

- Complete, unmodified license text: [`LICENSE`](../LICENSE) (`https://polyformproject.org/licenses/noncommercial/1.0.0`)
- First-party copyright notice: [`NOTICE`](../NOTICE) (`Required Notice: Copyright (c) 2027 Vasu Garg`)
- Third-party dependency notices: [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md)

> This document is an informative summary, not legal advice. If there is any conflict, the exact
> terms of [`LICENSE`](../LICENSE) govern.

## Permitted vs. prohibited uses

### Personal use (permitted)
You may download, run, self-host, study, and modify DayPlan for personal, non-commercial purposes —
including hobby projects, personal study, research, experimentation, and personal daily planning.

- Running DayPlan on **personally owned hardware** (e.g., a home server, desktop, or Raspberry Pi) is
  permitted.
- Running DayPlan on **rented cloud infrastructure / a VPS** solely for personal self-hosting or
  another permitted non-commercial purpose does **not** by itself constitute commercial use.

### Permitted non-commercial organizational use
Under the *Noncommercial Organizations* section of PolyForm Noncommercial 1.0.0, use by any:
- charitable organization,
- educational institution,
- public research organization,
- public safety or health organization,
- environmental protection organization, or
- government institution

is a permitted purpose regardless of funding source.

### Commercial use (requires separate permission)
Unless expressly permitted under the license (such as the non-commercial organization categories
above or statutory fair use), commercial use requires a separate written license from the copyright
holder. Examples include:
- offering DayPlan as a **paid SaaS** or hosted subscription product,
- selling DayPlan or derivative works, or
- deploying DayPlan inside a for-profit business for commercial operations.

The copyright holder retains the right to grant separate commercial licenses in the future.

## Contributions

DayPlan welcomes bug reports, ideas, and community contributions. Before merging external
contributions into a PolyForm-licensed repository, the maintainer should confirm contribution terms
(so the maintainer keeps the ability to maintain and separately license DayPlan).

## Dependency compatibility & ownership summary

- **Code ownership (verified `git shortlog -sn --all`):** 100% of commits (`56/56` prior to this
  licensing commit) are authored solely by Vasu Garg (`gargvasu`).
- **Rust dependencies (`aarch64-unknown-linux-gnu`, 279 external crates):** zero GPL/AGPL/LGPL/SSPL
  or unlicensed crates. Six crates use `MPL-2.0` (`webauthn-rs` family and `crypto-glue`), which is
  weak file-level copyleft and compatible with `PolyForm-Noncommercial-1.0.0` as long as notices
  are preserved and any modifications to those MPL-2.0 files remain under MPL-2.0. All other 273
  crates use permissive licenses (`MIT`, `Apache-2.0`, `ISC`, `BSD-2/3-Clause`, `BSL-1.0`,
  `Unicode-3.0`, `Zlib`, `Unlicense`, `CC0-1.0`, `MIT-0`).
- **Frontend/npm dependencies (477 packages, prod + dev):** zero GPL/AGPL/LGPL/SSPL or unlicensed
  packages. Two build-time tools use `MPL-2.0` (`lightningcss*`), one build-time dataset uses
  `CC-BY-4.0` (`caniuse-lite`), and one transitive unused font package uses `OFL-1.1`
  (`@fontsource-variable/geist`). All other 473 packages use permissive licenses (`MIT`, `Apache-2.0`,
  `ISC`, `BSD-2/3-Clause`, `BlueOak-1.0.0`, `0BSD`).
- Third-party dependencies remain under their own licenses and are **not** relicensed under
  `PolyForm-Noncommercial-1.0.0`.
