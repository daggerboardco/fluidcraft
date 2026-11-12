# Publication privacy gate

Before a push, PR, issue, comment, release or artifact upload, inspect exact outgoing
content and obtain task-required authorization. Use relative paths, neutral hardware
descriptions and placeholders. Remove private paths, host/user identities, network addresses,
credentials, private links and unpublished designs. Inspect screenshots, logs, archives,
filenames, metadata and generated artifacts too.

## Automated guard

~~~sh
python3 -m unittest discover -s scripts -p 'test_*.py'
python3 scripts/check_privacy.py --base <base-commit>
~~~

Use the last commit accepted at the destination as base. The checker scans tracked
working-tree contents and names, plus outgoing messages in base..HEAD. Without a base it
scans all reachable HEAD messages. CI supplies the PR base or pre-push commit; initial
pushes scan all reachable messages. Untracked additions are not covered: inspect before
staging and rerun after staging.

Diagnostics show only item numbers and rule categories, never matched text or filenames.
Investigate locally and keep findings redacted. This dependency-free repository guard is
not exhaustive privacy or secret detection. It catches common private path/network and
credential patterns, not arbitrary hostnames, encoded secrets or confidential intent.
Binary files receive byte-pattern checks, not archive/image/metadata interpretation.
Manual review and established secret scanners remain useful complements.

## History and incidents

Inspect outgoing historical blobs too: removed secrets can remain in earlier commits.
This working-tree/message guard does not replace history review. Before republication or
history cleanup, inspect blobs and commit messages, then independently verify a fresh
remote clone and retained PR refs. Rewriting or republication requires explicit approval.
If a credential escaped, stop publication, notify the owner privately and rotate/revoke it;
removing visible text is not revocation. Keep public incident details redacted.
