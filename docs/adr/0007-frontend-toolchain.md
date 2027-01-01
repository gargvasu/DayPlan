# ADR-0007: Frontend toolchain

Status: accepted · Date: 2027-01-01

**Context.** Mobile-first React UI, strict typing, small bundle, reproducible builds, no unnecessary dependencies.

**Decision.** React 19, TypeScript **~6.0** (strict, `noUncheckedIndexedAccess`), Vite 8, Tailwind 4 (CSS-first,
`@tailwindcss/vite`), shadcn/ui (radix base, Nova preset, components added only when used), pnpm 11 pinned via
`packageManager`, Node 24, ESLint 10 with type-aware `strictTypeChecked` (enforces `no-floating-promises`),
Prettier + Tailwind class sorting, Vitest + Testing Library. System font stack (no web font). Playwright arrives with
M4.

**Why TypeScript 6, not 7.** TypeScript 7 is `latest` on npm, but `typescript-eslint` 8.79 supports
`>=4.8.4 <6.1.0`; type-aware linting matters more than compiler speed. Revisit when typescript-eslint supports 7.

**Alternatives rejected.** Oxlint (the official template's default; weaker type-aware rules today), Biome (Tailwind 4
CSS support and React-hooks rule parity unverified), npm (pnpm's stricter dependency layout and script policy).

**Consequences.** Baseline bundle 81.76 kB gzip JS + 4.41 kB CSS. Tooling versions move fast; upgrades are deliberate,
lockfile-committed commits.
