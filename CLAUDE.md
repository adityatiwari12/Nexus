# CLAUDE.md — Nexus

## Project context

Nexus is an open-source, local-first Windows file explorer built for fast file retrieval, deterministic intelligent search, safe download organization and a refined desktop interface. The primary stack is Rust, Tauri 2, React, TypeScript, SQLite, Tantivy and native Windows APIs.

Repository: https://github.com/adityatiwari12/Nexus

## 1. Read before doing anything

At the start of every task:

1. Read this file and any applicable AGENTS.md, repository-specific coding standards and nested instructions.
2. Read prompt.md, design.md and system.md. Treat them as the product, UI and architecture specifications.
3. Read README, relevant architecture decisions, existing source, tests and issue/ticket details. Understand how the existing implementation works before editing it.
4. Run Git status, inspect the current branch and remote, and inspect relevant recent commits. Never overwrite unrelated user changes.
5. Identify requirements, constraints, edge cases and acceptance criteria. Ask only when a decision is genuinely blocking.
6. Check the relevant application behavior on the target platform where possible; do not make assumptions based solely on filenames or an error message.

If documentation conflicts with observed code or a newer explicit request, explain the discrepancy, follow the user's latest instructions, and update documentation when the implementation changes.

## 2. Mandatory Git workflow

**Every independently complete small step, feature, bug fix, refactor, test addition or documentation change must have its own Git commit and be pushed to the Nexus GitHub repository immediately after verification.** Do not wait until an entire milestone is finished. Do not combine unrelated changes into one large commit.

Before starting:

- Confirm the intended working branch, clean/dirty state and configured origin.
- Origin is expected to point to the Nexus repository above. Do not silently change a remote.
- Fetch from origin. If the branch is behind or has diverged, preserve local changes and resolve safely; never force-push or overwrite someone else's commits.
- Work on the current user-approved branch; do not switch branches or create a PR without need or instructions. Respect branch protection and project workflow.

For each small step:

1. Implement the smallest coherent, independently verifiable change.
2. Run relevant format, lint, typecheck and tests; compile/build where applicable.
3. Inspect the actual diff, including staged changes. Confirm the intended behavior, no regressions, no secrets and no unrelated changes.
4. Stage only the files belonging to this step (explicit paths or carefully reviewed hunks).
5. Commit with a concise conventional commit message.
6. Push to the actual intended remote branch.
7. Confirm the push succeeded and record the actual commit hash, change, checks and branch.
8. Only then proceed to the next independent step.

Example (adapt commands and paths to the real repository):

    git status --short --branch
    git diff
    git add path/to/changed-file path/to/relevant-test
    git diff --cached --check
    git diff --cached --stat
    git diff --cached
    git commit -m "feat(search): parse relative date filters"
    git push
    git status --short --branch
    git log -1 --oneline

If this is a new branch with no upstream, confirm the intended branch and use git push -u origin <branch>. Never hard-code main if the user is working elsewhere.

### Commit message rules

Use Conventional Commits with a meaningful scope where possible:

- feat(search): add deterministic source filters
- fix(index): reconcile renamed directory entries
- perf(explorer): virtualize directory results
- refactor(operations): isolate conflict handling
- test(downloads): cover duplicate completion events
- docs(architecture): explain journal recovery
- chore(ci): add Windows build validation

Use imperative language. No vague “update files”, “changes”, “fix stuff” or misleading claims. Include a body only when needed to clarify rationale, migration or risk.

### Authorship — mandatory

- **Never add Claude, Anthropic, Claude Code, Codex, ChatGPT, OpenAI or any AI assistant as a co-author on a commit.**
- Do not include any AI-related Co-authored-by trailer, email address, “Generated with Claude Code” attribution or signature in commit messages.
- Use the repository/user's existing configured Git identity. Do not spoof an identity or change global Git configuration.
- Before committing, check the actual commit message for automatically inserted AI trailers. If necessary configure the code agent's commit attribution to empty for this repository using its supported settings; verify the result, do not bypass security hooks.
- If attribution is inadvertently added to an unpushed commit, correct it safely before pushing. Never rewrite already shared history without explicit approval; report an already-pushed error.
- Preserve genuine human co-authorship if explicitly required by the user/project.

### Failure handling

- Never commit known-broken or unreviewed changes just to satisfy cadence. Each commit should be coherent and pass relevant checks. If environmental testing is impossible, document exactly what remains unverified and do not falsely claim it passed.
- If checks fail, identify the root cause and fix it before committing. Do not disable tests or weaken checks to obtain a passing result.
- If Git authentication, remote access, branch protection, a hook, CI status, merge conflict or push fails, report the actual issue; do not claim success, bypass protection or repeatedly attempt unsafe pushes. Preserve the local commit and resolve the blocker before continuing normal commit/push cadence.
- Never use git push --force, git reset --hard, destructive clean/checkout commands, rebase of published commits, or amend unrelated commits without explicit authorization.
- Never commit .env, credentials, tokens, signing keys, private files, real-user index databases, user paths/content in logs, target/node_modules or generated build artifacts unless explicitly intended.
- Never commit an empty change solely to create a milestone.

## 3. Engineering sequence

For each issue or feature:

1. Understand the current system. Trace the relevant UI, typed IPC, Rust engine, database and platform integration paths before deciding where the fix belongs.
2. For a bug: reproduce it, determine the expected vs observed behavior, identify the root cause, design a minimal correction, add a regression test, validate the original repro and adjacent behaviors. Fix the cause, not merely the visible symptom.
3. For a feature: define the smallest complete vertical slice, contract, failure behavior, privacy impact and measurable acceptance criteria.
4. Implement incrementally. Keep public contracts stable whenever possible. Review your own diff against the specification and existing conventions.
5. Test, commit and push according to section 2. Repeat for each distinct small step.

When working from a ticket, do not skip analysis, reproduction or validation just because a proposed fix looks obvious. Avoid unrelated refactors, unnecessary dependency changes and speculative abstractions.

## 4. Architecture and coding standards

- Rust is the core engine; use Tauri 2 for Windows desktop, React/TypeScript for UI, SQLite for metadata and optional Tantivy for content. Use native Windows APIs for filesystem and shell integration where justified.
- Follow Cargo workspace boundaries and current coding conventions. Keep platform adapters separate from deterministic query parser, ranking and rules. Use small, testable modules and clear domain types.
- Use typed errors/results, meaningful logs, bounded queues, cancellation, RAII and safe Rust by default. Document every unsafe block and narrow its scope. Never hide errors, panic on routine I/O or use unchecked assumptions.
- All filesystem requests originate from validated typed IPC. Do not expose arbitrary command execution or broad filesystem access to the frontend. Validate live identity, permission, path, reparse point and scope before operations.
- Rust/TypeScript contracts must agree. Avoid any unless absolutely necessary and documented. Avoid duplicated business logic in the UI.
- Keep dependencies minimal, pinned through lockfiles, compatible with current versions and audited. Do not introduce Electron, LLMs, embeddings, cloud services or unnecessary runtime dependencies.
- No fake data or placeholder success in production. Demo fixtures must be labeled and isolated. Do not hard-code machine-specific paths or personal data.
- Document new migrations, API contracts, platform assumptions and architecture decisions with the relevant code change.

## 5. Performance rules

Nexus must prioritize responsiveness over feature count.

- Never perform blocking disk I/O, directory walks, file hashing, document extraction or thumbnail decoding on the UI thread.
- Page and virtualize large result sets. Cancel stale searches, bound work, cache intelligently, and coalesce high-frequency events.
- Separate interactive browsing from indexing; allow folder navigation before initial indexing finishes. Index incrementally using watchers and reconcile missed events.
- Use bounded candidate retrieval before fuzzy ranking. Avoid full-drive scans, indiscriminate searches and entire-index JSON payloads on every keystroke.
- Run content indexing at lower priority with quotas and cancellation. Use opt-in and metadata-only defaults.
- Profile before optimizing. Measure real Windows behavior using the metrics in system.md; record OS/hardware, dataset, warm/cold state and p50/p95/p99 when appropriate.
- Never claim latency, memory, startup or Windows compatibility that was not actually measured.

## 6. File safety, privacy and security

- The main app is standard-user, never elevated. A privileged journal provider, if approved, must be narrowly scoped, independently reviewed and unable to expose inaccessible metadata or perform arbitrary file actions.
- Never bypass OS ACLs; never index outside approved roots. Respect junctions/symlinks, offline volumes, cloud placeholders, locked files, Unicode and long paths.
- Never silently overwrite, delete, move or rename real user files. Use explicit authorization, conflict handling, operation journal and safe undo where supported. Permanent deletion requires confirmation. Validate live identity/revision before destructive actions.
- Download origin may be unknown. Do not invent sources. Default to virtual organization; auto-move requires explicit enablement, verified completion and sufficient source confidence.
- Sensitive metadata and content remain on device. No telemetry by default, no secrets in logs, no browser query strings or tokens by default.
- Treat filenames, paths, extension events and document contents as untrusted. No active content, macros, remote fetches or arbitrary execution in previews. Enforce quotas, isolation and safe failure.
- Use test-owned disposable directories for destructive tests; never run them against a real Downloads, Documents or desktop folder.

## 7. UI development rules

- Read design.md before any UI change. The reference image inspires the violet palette, restrained rounded surfaces and hierarchy, not an exact interface clone.
- Implement functional Light, Dark and System themes using shared tokens. Do not hard-code theme-dependent color values.
- Favor dense file lists, compact actions, clear breadcrumbs, tabs, keyboard shortcuts, virtualized result views and a responsive inspector over decorative dashboard cards.
- Preserve accessibility: semantic roles, accessible names, visible focus, adequate contrast, keyboard use, Windows DPI scaling and reduced motion.
- For every new UI state implement empty, loading/partial, error, offline and disabled behavior as relevant. All buttons must be functional or accurately indicate why unavailable.
- Test narrow windows, long paths/names, large lists and both themes. Maintain consistent spacing, typography and icons. Avoid artificial loading delays and unnecessarily large animations.

## 8. Quality gates

Use repository-defined scripts when available. Typical checks, only where applicable:

    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace
    npm run lint
    npm run typecheck
    npm run test
    npm run build

- For UI changes: component/integration tests plus manual screen/keyboard validation.
- For Rust/search: unit and relevant integration tests, deterministic output, error tests and benchmark regression if performance sensitive.
- For Windows-native changes: run on Windows, test real OS APIs, permissions, long paths, watcher recovery, file collision and cancellation. Mock/Linux passes are not Windows validation.
- For bug fixes: include focused regression tests if practicable.
- For database changes: test migrations, restart/recovery and compatibility. Never mutate personal data during tests.
- For documentation-only changes: verify links, terminology, command accuracy and consistency with current implementation.
- Do not automatically run massive or destructive test/load operations without a bounded fixture plan.

Report exact commands that passed, failed or could not run. Check CI results when available; a pushed commit does not prove CI succeeded.

## 9. Reporting and definition of done

After each small pushed commit, report:

    Change:
    Tests/validation:
    Commit: <actual hash and subject>
    Push: <remote/branch, success or precise blocker>
    Remaining risks or next step:

A step is complete when its implementation matches acceptance criteria, relevant validation has run, the change is reviewed and documented, the commit has no AI co-author attribution, and its push is verified. Do not mark an unverified feature as complete. Keep the user informed if a blocker prevents progress.

Continue with the next small step only after the prior step's checks and push succeed, or after the user explicitly directs how to handle a blocker.
