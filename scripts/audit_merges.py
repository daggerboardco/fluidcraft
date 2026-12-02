"""List merged pull requests that lack an independent approving review (#18).

Read-only: it asks GitHub (through the `gh` CLI the developer is logged in
with) for merged pull requests and their reviews, and reports each one whose
merge had no APPROVED review from someone other than its author. It changes
nothing and posts nothing. Bots (dependabot) are listed separately.

    python3 scripts/audit_merges.py --repo OWNER/NAME --limit 100
"""
import argparse
import json
import subprocess
import sys

BOTS = {'dependabot', 'dependabot[bot]', 'github-actions', 'github-actions[bot]'}


def audit(pulls):
    """Split merged pulls into (reviewed, unreviewed, bots)."""
    reviewed, unreviewed, bots = [], [], []
    for pr in pulls:
        author = (pr.get('author') or {}).get('login', '')
        if author in BOTS or author.endswith('[bot]') or author.startswith('app/'):
            bots.append(pr['number'])
            continue
        approvers = {(r.get('author') or {}).get('login', '') for r in pr.get('reviews', [])
                     if r.get('state') == 'APPROVED'}
        approvers.discard(author)
        approvers.discard('')
        (reviewed if approvers else unreviewed).append(pr['number'])
    return reviewed, unreviewed, bots


def fetch(repo, limit):
    out = subprocess.run(
        ['gh', 'pr', 'list', '--repo', repo, '--state', 'merged', '--limit', str(limit),
         '--json', 'number,author,reviews,mergedAt'],
        check=True, capture_output=True, text=True).stdout
    return json.loads(out)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--repo', required=True)
    parser.add_argument('--limit', type=int, default=100)
    args = parser.parse_args()
    reviewed, unreviewed, bots = audit(fetch(args.repo, args.limit))
    print(f'merged with an independent approval: {len(reviewed)}')
    print(f'merged without one: {len(unreviewed)}' + (f": {', '.join(f'#{n}' for n in unreviewed)}" if unreviewed else ''))
    print(f'bot pull requests: {len(bots)}')
    sys.exit(1 if unreviewed else 0)
