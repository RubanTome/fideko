import unittest

from next_version import (
    INITIAL_VERSION,
    bump_kind,
    latest_version,
    next_version,
    parse_tag,
    release_notes,
)


class NextVersionTests(unittest.TestCase):
    def test_only_plain_release_tags_count(self):
        self.assertEqual(parse_tag("v1.2.3"), (1, 2, 3))
        self.assertIsNone(parse_tag("image-latest"))
        self.assertIsNone(parse_tag("v1.2"))
        self.assertIsNone(parse_tag("v1.2.3-rc.1"))
        # Numeric, not alphabetical, order.
        self.assertEqual(latest_version(["v1.9.0", "v1.10.0", "image-staging"]), (1, 10, 0))

    def test_first_release_is_the_initial_version(self):
        self.assertEqual(next_version(["image-latest"], ["feat: anything"]), INITIAL_VERSION)

    def test_fixes_and_chores_bump_the_patch(self):
        self.assertEqual(bump_kind(["fix(ui): align", "chore: deps", "docs: typo"]), "patch")
        self.assertEqual(next_version(["v1.2.3"], ["fix: x"]), (1, 2, 4))

    def test_features_bump_the_minor(self):
        self.assertEqual(next_version(["v1.2.3"], ["fix: x", "feat(ibkr): import"]), (1, 3, 0))
        # A pull request title in a merge commit body counts too.
        merge = "Merge pull request #7 from RubanTome/chart\n\nfeat(chart): new chart"
        self.assertEqual(bump_kind([merge]), "minor")

    def test_breaking_changes_bump_the_major(self):
        self.assertEqual(next_version(["v1.2.3"], ["feat(api)!: drop v1"]), (2, 0, 0))
        self.assertEqual(
            bump_kind(["fix: x\n\nBREAKING CHANGE: the config file moved"]), "major"
        )

    def test_feature_words_inside_a_sentence_do_not_count(self):
        self.assertEqual(bump_kind(["fix: the feat: prefix in a message"]), "patch")

    def test_notes_list_pull_request_titles_oldest_first(self):
        notes = release_notes(
            [
                "Merge pull request #9 from RubanTome/b\n\nfix(ui): second",
                "chore: direct commit",
                "Merge pull request #8 from RubanTome/a\n\nfeat: first",
            ]
        )
        self.assertEqual(notes, "- feat: first (#8)\n- chore: direct commit\n- fix(ui): second (#9)")


if __name__ == "__main__":
    unittest.main()
