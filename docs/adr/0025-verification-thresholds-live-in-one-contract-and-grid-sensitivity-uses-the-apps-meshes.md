# Verification thresholds live in one contract, and grid sensitivity uses the app's meshes

docs/validation.md requires acceptance thresholds to be agreed before tuning, approved by the owner and never loosened to make a run pass. Once set, a threshold is in practice permanent, so it needs one home that tests and reviewers can point to. The approved cases and tolerances are in docs/verification.md (V1–V8); each test that asserts one cites its number, and a change to a threshold is a change to that page with the owner's approval in the pull request.

Grid sensitivity (V3) is checked on the meshes the app itself makes: the laminar pipe on three cell sizes, with the spread of the developed pressure gradient over its Hagen–Poiseuille value at most 2 %. When the three values are not monotonic, the result is reported as such and no discretisation uncertainty is claimed. The grid convergence index of Celik et al. (2008) is valid only for a systematically refined mesh family in the asymptotic range, and the app's mesher does not refine its wall layers and castellation in proportion to the background cell size: the first measured family had effective ratios of 1.37 and 1.32 instead of √2, and was not monotonic. A formal uncertainty from a structured pipe mesh family is left to #147.

## Considered options

- **A formal GCI ≤ 2 % on a structured pipe mesh family, now:** deferred. It verifies the discretisation, but not the meshes users get, and building the family would hold up the contract.
- **Both the spread limit and a structured-family GCI, now:** deferred for the same reason; the structured family follows as its own issue.
- **Thresholds next to each test only:** rejected. A tolerance in a test file can be edited in the same change that makes it pass, without the owner seeing it as a threshold change.

## Consequences

- "Grid independent" is not claimed for the app's meshes; the spread and the monotonicity are reported.
- V6 (mass imbalance) and V7 (serial against parallel) are approved at 0.1 % but are enforced only after one measured run each is recorded, so the first enforcement is not a guess.
- Adding a verification case means adding a row to docs/verification.md first.
