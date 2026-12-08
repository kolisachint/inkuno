#!/usr/bin/env python3
"""Copy the named screenshots out of an `xcresulttool export attachments` folder.

Usage: copy-ui-screenshots.py <export-dir> <out-dir>

Xcode writes one file per attachment plus manifest.json. Each attachment's name is the one the UI walk
gave it (suggestedHumanReadableName); the `_<n>_<UUID>` suffix Xcode adds is dropped. Used by
export-screenshots.sh and by the iOS leg of the CI `apple` job (ci.yml), so both publish the same names.
"""
import json
import os
import re
import shutil
import sys


def main(src, dst):
    os.makedirs(dst, exist_ok=True)
    with open(os.path.join(src, "manifest.json")) as handle:
        manifest = json.load(handle)

    count = 0
    for test in manifest:
        for attachment in test.get("attachments", []):
            exported = attachment.get("exportedFileName")
            suggested = attachment.get("suggestedHumanReadableName", "")
            if not exported or not suggested:
                continue
            name = re.sub(r"_\d+_[0-9A-Fa-f-]{36}(?=\.[A-Za-z]+$)", "", suggested)
            shutil.copyfile(os.path.join(src, exported), os.path.join(dst, name))
            count += 1
            print(name)
    print(f"{count} screenshots in {dst}")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(sys.argv[1], sys.argv[2])
