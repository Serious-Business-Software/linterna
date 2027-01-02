import unittest
from manifests import leads


class Features(unittest.TestCase):
    def test_forwarding(self):
        settings = {"dependencies": {"one-d": {"optional": True}, "two": {"optional": True},
                                     "other": "1"},
                    "features": {"default": ["client"], "client": ["dep:one-d", "two/std"],
                                 "external": []}}
        hits = [(rule, key) for rule, key, _ in leads(settings, "use one_d; use two;")]
        self.assertEqual(hits, [("unused-dependency", "other"),
                                ("default-fanout", "one-d, two"),
                                ("external-feature", "external")])

    def test_weak_feature(self):
        settings = {"dependencies": {"abc": {"optional": True}, "xyz": {"optional": True}},
                    "features": {"default": ["abc?/std", "xyz"]}}
        self.assertFalse(list(leads(settings, "abc xyz")))
