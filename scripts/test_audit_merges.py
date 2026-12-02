"""Unit tests for the read-only merge audit (#18); no network."""
import unittest
from audit_merges import audit


def pr(number, author, *reviews, merged='2026-12-01T12:00:00Z'):
    return {'number': number, 'author': {'login': author}, 'mergedAt': merged,
            'reviews': [{'author': {'login': who}, 'state': state,
                         'submittedAt': '2026-12-01T11:00:00Z'} for who, state in reviews]}


class MergeAudit(unittest.TestCase):
    def test_only_an_approval_by_someone_else_counts(self):
        reviewed, unreviewed, bots = audit([
            pr(1, 'alice', ('bob', 'APPROVED')),
            pr(2, 'alice', ('alice', 'APPROVED')),
            pr(3, 'alice', ('bob', 'COMMENTED'), ('carol', 'CHANGES_REQUESTED')),
            pr(4, 'alice'),
            pr(5, 'dependabot[bot]'),
            pr(7, 'app/dependabot'),
            {'number': 6, 'author': None, 'reviews': [{'author': None, 'state': 'APPROVED'}]},
        ])
        self.assertEqual(reviewed, [1])
        self.assertEqual(unreviewed, [2, 3, 4, 6])
        self.assertEqual(bots, [5, 7])

    def test_an_approval_after_the_merge_does_not_count(self):
        late = pr(8, 'alice', ('bob', 'APPROVED'))
        late['reviews'][0]['submittedAt'] = '2026-12-01T13:00:00Z'
        on_time = pr(9, 'alice', ('bob', 'APPROVED'))
        unknown = pr(10, 'alice', ('bob', 'APPROVED'))
        del unknown['reviews'][0]['submittedAt']
        reviewed, unreviewed, _ = audit([late, on_time, unknown])
        self.assertEqual(reviewed, [9])
        self.assertEqual(unreviewed, [8, 10])


if __name__ == '__main__':
    unittest.main()
