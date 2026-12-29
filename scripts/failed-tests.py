#!/usr/bin/env python3
"""Prints what xcodebuild has to be told to run the tests again that failed: one "-only-testing:" in each line.

    scripts/failed-tests.py <result.xcresult>

A Swift suite runs again as a whole, because xcodebuild finds its tests only by the suite. Ends with an error when it can't
name every one that failed, such as when the app crashed before a test began.
"""
import json
import subprocess
import sys


def failed(node, bundle=""):
    """Every test in there that failed, with its bundle."""
    kind = node.get("nodeType", "")
    if kind.endswith("test bundle"):
        bundle = node["name"]
    if kind == "Test Case":
        return [(bundle, node.get("nodeIdentifier", ""))] if node.get("result") == "Failed" else []
    return [each for child in node.get("children", []) for each in failed(child, bundle)]


def names(tests):
    found = [each for node in tests["testNodes"] for each in failed(node)]
    if not found:
        return None
    again = set()
    for bundle, test in found:
        suite, _, name = test.rpartition("/")
        if not bundle or not suite:
            return None
        again.add(f"-only-testing:{bundle}/{test}" if name.startswith("test") and "(" not in name else f"-only-testing:{bundle}/{suite}")
    return sorted(again)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    said = subprocess.run(["xcrun", "xcresulttool", "get", "test-results", "tests", "--path", sys.argv[1]], capture_output=True, text=True)
    if said.returncode:
        sys.exit(said.stderr)
    found = names(json.loads(said.stdout))
    if not found:
        sys.exit("No failed test that can be named")
    print("\n".join(found))
