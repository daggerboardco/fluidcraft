# Enforcing review and merge gates in a private repository (proposal for #18)

Status: **proposal for the owner to decide**. Nothing here changes repository settings,
visibility or plans; those are the owner's.

## What is enforced today

| Gate | How | Enforced? |
|---|---|---|
| Build, lint (fmt, clippy), privacy, GUI tests, base branch | `.github/workflows/ci.yml`, `pr-base.yml` on every pull request | they run and report, but a failing check does not stop the merge button: branch protection and rulesets are not available for this private repository on its current plan (the protection API answers 403) |
| Independent review | CONTRIBUTING.md; review agents' reports in pull request bodies and comments | policy only |
| Code owners | `CODEOWNERS` | advisory without branch protection |
| No reference-product names, no private paths, history guards | local git hooks in the maintainer's clone; `scripts/check_privacy.py` in CI | local hooks only stop pushes from that clone |

**Audit (read-only):** `scripts/audit_merges.py` lists merged pull requests without an
APPROVED review by someone other than the author, submitted before the merge (an
approval given afterwards gated nothing). On all 87 merged pull requests (read on
2026-12-02 with `--limit 1000`): 0 merged with such an approval, 78 merged without one, 9 by
bots. Independent reviews
happened (agent reviews reported in the pull requests), but GitHub records none of them
as an approval, because the pull requests and the reviews come from the same account,
and GitHub does not let an author approve their own pull request.

## Options

| Option | What it enforces | Cost / effect | Owner decision |
|---|---|---|---|
| A. A paid plan that offers branch protection or rulesets for private repositories | required checks and required approving reviews, code-owner review, no direct pushes to master | a monthly cost | spend |
| B. Make the repository public | the same protection, free | publication | visibility |
| C. A second GitHub account (a machine user or the reviewer's own) that submits the independent review as a real approval | approvals become visible in GitHub's record; still not required without A or B | an account to manage; its token must be kept out of the repository | accounts |
| D. A required-review check: a workflow that fails a pull request unless an approval by someone other than the author exists | makes the missing review visible as a red check | free; advisory without A or B (the button still merges) | none, but only useful with C |
| E. A post-merge audit: run `scripts/audit_merges.py` on a schedule and open an issue for each unreviewed merge | detects, after the fact | free; an automated issue writer in CI | automation that writes issues |
| F. Local push guard in the maintainer's clone (exists): refuse pushes to master | stops accidental pushes from that clone | free; does not cover the web merge button or other clones | none |

## Recommendation

- If spending or publication is acceptable: **A or B**, with required checks
  (build, lint, gui, privacy, pr-base), one required approving review, code-owner
  review on owned paths, and no direct pushes to master. Then **C** so the
  independent review is the approval.
- If neither: **C + D + E**: approvals become real GitHub reviews, a red check shows
  their absence, and the audit catches anything merged anyway. Record in CONTRIBUTING
  that merging stays a manual owner action until A or B.

## Remaining gaps whatever is chosen

- Numerical evidence (docs/validation.md) is reviewed, not checked by CI; the
  OpenFOAM tests are opt-in and need OpenFOAM installed.
- The GUI tests need a display stack in CI; they run there now, but offscreen only.
- Reviews by agents run under the owner's account unless C is taken.
