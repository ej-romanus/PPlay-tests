#!/usr/bin/env python3
"""Writes the list in which a Mac's PPlay finds the newest version, signed with PPlay's own key.

    scripts/appcast.py <number> <PPlay-mac.zip> <Sparkle's sign_update> <file with the key> <address of the zip>
"""
import datetime
import email.utils
import pathlib
import subprocess
import sys
from xml.sax.saxutils import quoteattr


def appcast(number, file, tool, key, address):
    signed = subprocess.run([str(tool), "--ed-key-file", str(key), "-p", str(file)], capture_output=True, text=True)
    signature = signed.stdout.strip()
    # The tool says what is wrong where the signature would be.
    if signed.returncode or not signature or len(signature.split()) != 1:
        raise SystemExit("The version for the Mac couldn't be signed")
    now = email.utils.format_datetime(datetime.datetime.now(datetime.timezone.utc))
    return f"""<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>PPlay</title>
    <item>
      <title>PPlay {number}</title>
      <pubDate>{now}</pubDate>
      <sparkle:version>{number}</sparkle:version>
      <sparkle:shortVersionString>{number}</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
      <enclosure url={quoteattr(address)} length="{pathlib.Path(file).stat().st_size}" type="application/octet-stream" sparkle:edSignature="{signature}"/>
    </item>
  </channel>
</rss>
"""


if __name__ == "__main__":
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    print(appcast(*sys.argv[1:]), end="")
