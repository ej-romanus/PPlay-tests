"""Where the data lies: the folder in TASTE_DATA, with raw/, ml/ and w/ (what the scripts leave for each other)."""
import os
DATA = os.environ.get('TASTE_DATA', '/data')
HERE = os.path.dirname(os.path.abspath(__file__))
