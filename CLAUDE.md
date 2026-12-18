# 96k-fps

A procedural first-person game in one HTML page of at most 98,304 bytes. `no_std` Rust (wasm) generates
the content; `src/game.js` draws it with WebGL2. Read [README.md](README.md) first.

- The concept, plan and open questions live in [docs/spec/concept.md](docs/spec/concept.md) and
  decisions in [docs/adr/](docs/adr/README.md). Update them with the code.
- Run `npm test` before every commit. It builds and fails if the page is over budget.
- Report size changes: paste the build's size table into the PR description when it changes.
- Generation must stay deterministic ([ADR-0004](docs/adr/0004-deterministic-generation.md)): no
  imports into the wasm module, no fast-math. When content changes on purpose, update `GOLDEN`
  in `test/build.test.mjs` in the same commit.
- Versions follow semver (`MAJOR.MINOR.PATCH`, pre-releases like `0.1.0-alpha`). Bump
  `package.json` and add a `CHANGELOG.md` entry in the PR that changes behaviour or content.
- Branches: `type/short-description`, lowercase with hyphens. Types: `feature`, `bugfix`,
  `hotfix`, `release`, `docs`, `refactor`, `test`, `chore` (for example `feature/touch-controls`,
  `release/v0.2.0`).
- Commits: `type(optional-scope): summary`, imperative mood, subject at most 50 characters,
  a body when it helps, one logical change per commit. Types: `feat`, `fix`, `docs`, `refactor`,
  `test`, `chore`, `perf`, `revert`, `build`, `ci` (for example `feat(textures): add rust op`).
- Keep PR descriptions succinct: a short summary line or two, the size table if it changed,
  and how it was tested. No long narratives. Follow
  [.github/pull_request_template.md](.github/pull_request_template.md), also when a PR is
  opened through the API, which does not fill it in.
- Pushes to `main` publish `dist/` to GitHub Pages after `npm test` passes, so `main` must
  always build and stay within budget.
- Every change must keep working on phones ([ADR-0001](docs/adr/0001-phones-are-a-target.md)).
  `npm run shot` checks a desktop and a Pixel 7 viewport and saves screenshots to `dist/shots/`.
