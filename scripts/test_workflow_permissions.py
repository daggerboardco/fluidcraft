"""Workflow token permissions: write access is given to the jobs that need it,
never to a whole workflow (where every job, and every action it runs, gets it).

Reads .github/workflows/*.yml as text (no YAML library on CI's Python): the
workflow-level `permissions:` block is the one that starts in column 0.
"""
from pathlib import Path
import re
import unittest

WORKFLOWS = Path(__file__).resolve().parent.parent / '.github' / 'workflows'


def workflow_permissions(text):
    """The lines of the workflow-level permissions block (column 0)."""
    lines = text.splitlines()
    for i, line in enumerate(lines):
        if re.match(r'permissions\s*:', line):
            block = [line]
            for more in lines[i + 1:]:
                if more and not more[0].isspace() and not more.startswith('#'):
                    break
                block.append(more)
            return block
    return []


class WorkflowPermissions(unittest.TestCase):
    def test_every_workflow_sets_its_permissions_and_grants_no_write_at_its_level(self):
        files = sorted(WORKFLOWS.glob('*.yml'))
        self.assertTrue(files)
        for path in files:
            with self.subTest(path.name):
                block = workflow_permissions(path.read_text())
                self.assertTrue(block, f'{path.name} has no workflow-level permissions')
                self.assertFalse([line for line in block if re.search(r':\s*write\b', line)
                                  or 'write-all' in line], block)

    def test_the_pre_publish_check_gives_its_write_access_to_its_job(self):
        text = (WORKFLOWS / 'pre-publish.yml').read_text()
        self.assertEqual([line.strip() for line in workflow_permissions(text) if line.strip()],
                         ['permissions: {}'])
        job = text.split('\njobs:\n', 1)[1]
        self.assertRegex(job, r'\n    permissions:\n      contents: write\n')
        self.assertIn('persist-credentials: false', job)


if __name__ == '__main__':
    unittest.main()
