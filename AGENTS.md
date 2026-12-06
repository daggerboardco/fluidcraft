# Fluidcraft contributor instructions

Read [CONTRIBUTING.md](CONTRIBUTING.md) before work and follow the approved [roadmap](roadmap.md).
Humans and agents meet the same review and evidence standards.

1. Inspect branch, changes, open issues and draft PRs before claiming a bounded task.
2. Coordinate dependencies and overlapping files; preserve others' work.
3. Test against agreed acceptance criteria and report actual evidence and limitations.
4. Review outgoing content for privacy and obtain an independent review verdict in the PR before merge.

Private paths, host identities, credentials and unpublished designs never belong in
publishable content, including commits and attachments. Use relative paths or placeholders.

## Task guidance

- Numerical behavior, geometry or acceptance claims: [validation](docs/validation.md).
- Claims, reviews, CI or releases: [CONTRIBUTING.md](CONTRIBUTING.md).
- Code review: [CODING_STANDARDS.md](CODING_STANDARDS.md) (files the app writes; user-visible text; Undo).
- Any external write or evidence attachment: [privacy](docs/privacy.md).
- Materials/new physics: [material contract](roadmap.md#material-contract).
- Dependencies, assets or packaging: [licensing](licensing.md); verify exact-version terms.

GitHub Issues owns status. Failed/skipped/unavailable checks are not passes. Distinguish
implemented, numerically verified and experimentally validated. Ask the owner before
changing scope, physics support, numerical thresholds or public release policy.
