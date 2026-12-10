"""Where the image evaluation keeps its files (#611): the directory named by the IMAGE_EVAL_ROOT environment variable.

It sits outside any repository and holds scripts/ (a copy of these files), llama-src/, llama-build/, venv/, images/,
models/, results/, logs/ and manifest.json (see README.md, "Layout"). There is no default: a script that would read
or write there stops with a message instead of guessing a folder.
"""
import os
import sys

VARIABLE = "IMAGE_EVAL_ROOT"


def root():
    """The evaluation directory, or exit with a message when IMAGE_EVAL_ROOT is not set."""
    value = os.environ.get(VARIABLE, "").strip()
    if not value:
        sys.exit(f"set {VARIABLE} to the evaluation directory (outside any repository; see README.md, \"Layout\")")
    return value


def path(*parts):
    """A path inside the evaluation directory."""
    return os.path.join(root(), *parts)


def help_if_asked(doc):
    """Print a script's description and exit when it is run with --help or -h (before anything else is read)."""
    if any(flag in sys.argv[1:] for flag in ("--help", "-h")):
        print((doc or "").strip())
        print(f"\nThe evaluation directory comes from {VARIABLE}.")
        sys.exit(0)
