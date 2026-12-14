from datetime import date
import unittest

from check_dependencies import check_policy


class CalendarPolicy(unittest.TestCase):
    def test_apps_without_an_exception_pass_across_the_deadline(self):
        policy = {"advisories": {"yanked": "deny"}}
        check_policy(policy, date(2027, 1, 31))
        check_policy(policy, date(2027, 2, 1))

    def test_apps_cannot_borrow_the_framework_exception(self):
        advisory = "RUSTSEC-2026-0543"
        for entry in (advisory, {"id": advisory, "reason": "Calendar compatibility"}):
            with self.subTest(entry=entry):
                policy = {"advisories": {"ignore": [entry]}}
                with self.assertRaisesRegex(ValueError, "only to the Myr framework"):
                    check_policy(policy, date(2027, 1, 31))
                with self.assertRaisesRegex(ValueError, "expired on 2027-02-01 UTC"):
                    check_policy(policy, date(2027, 2, 1))
