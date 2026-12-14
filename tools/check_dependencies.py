"""Keep the framework's temporary chrono exception out of the app policy."""

from datetime import date, datetime, timezone
from pathlib import Path
import sys


CHRONO = "RUSTSEC-2026-0543"
EXPIRES = date(2027, 2, 1)


def check_policy(policy, today):
    for entry in policy["advisories"].get("ignore", []):
        advisory = entry if isinstance(entry, str) else entry["id"]
        if advisory == CHRONO:
            reason = (
                f"expired on {EXPIRES} UTC" if today >= EXPIRES
                else "applies only to the Myr framework"
            )
            raise ValueError(
                f"{CHRONO} chrono exception {reason}. "
                "Remove it from deny.toml and check the app dependencies. "
                "See docs/dependencies.md."
            )


if __name__ == "__main__":
    import tomllib

    source = Path(__file__).resolve().parents[1] / "deny.toml"
    policy = tomllib.loads(source.read_text(encoding="utf-8"))
    try:
        check_policy(policy, datetime.now(timezone.utc).date())
    except ValueError as error:
        sys.exit(str(error))
