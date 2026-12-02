"""Unit tests for the read-only merge audit (#18); no network."""
import unittest
from audit_merges import audit


def pr(number, author, *reviews):
    return {'number': number, 'author': {'login': author},
            'reviews': [{'author': {'login': who}, 'state': state} for who, state in reviews]}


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


if __name__ == '__main__':
    unittest.main()
