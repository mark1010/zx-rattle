#!/bin/bash
# Downloads the Z80 test suites. It needs about 500 MB inside WSL, in /home/rattle/zxtests.
#
# From PowerShell, in the project's folder:
#   wsl -d Ubuntu -u root -- bash tools/get_tests.sh
set -euo pipefail
PROJECT=$(cd "$(dirname "$0")/.." && pwd)
DATA=/home/rattle/zxtests
mkdir -p "$DATA" "$PROJECT/tests"

# SingleStepTests, under the MIT licence
if [ ! -s "$DATA/z80.tar.gz" ]; then
  curl -fL https://codeload.github.com/SingleStepTests/z80/tar.gz/refs/heads/main -o "$DATA/z80.part"
  mv "$DATA/z80.part" "$DATA/z80.tar.gz"
fi
python3 -I "$PROJECT/tools/convert_tests.py" "$DATA/z80.tar.gz" "$DATA/z80tests.bin"
chown -R rattle:rattle "$DATA"

# ZEXDOC and ZEXALL, under the GPL version 2
for name in zexdoc.com zexall.com; do
  curl -fsSL "https://raw.githubusercontent.com/agn453/ZEXALL/main/$name" -o "$PROJECT/tests/$name"
done
curl -fsSL https://raw.githubusercontent.com/agn453/ZEXALL/main/LICENSE -o "$PROJECT/tests/ZEX-LICENSE.txt"
