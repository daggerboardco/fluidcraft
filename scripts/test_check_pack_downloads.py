"""Unit tests for the anonymous download check (#97); no network."""
import unittest
from check_pack_downloads import check, parse

REDIRECT = 'HTTP/2 302\r\nlocation: https://objects.example/x\r\n\r\nHTTP/2 200\r\ncontent-length: 16305018\r\n\r\n'


class PackDownloads(unittest.TestCase):
    def test_the_last_response_counts_after_redirects(self):
        self.assertEqual(parse(REDIRECT), (200, 16305018))
        self.assertEqual(parse('HTTP/2 404\r\ncontent-length: 9\r\n'), (404, 9))
        self.assertEqual(parse(''), (None, None))

    def test_a_pack_is_ok_only_at_200_with_its_pinned_size(self):
        entry = {'id': 'pipe', 'version': '0.1.0', 'url': 'u', 'size': 16305018}
        self.assertTrue(check([entry], lambda u: (200, 16305018))[0][4])
        self.assertFalse(check([entry], lambda u: (200, 5))[0][4], 'wrong size')
        self.assertFalse(check([entry], lambda u: (404, 9))[0][4], 'private or missing')
        self.assertTrue(check([entry], lambda u: (200, None))[0][4], 'size not sent')


if __name__ == '__main__':
    unittest.main()
