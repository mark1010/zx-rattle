#!/bin/bash
# Builds and runs the emulator inside WSL, as the `rattle` user and with the Windows drives hidden,
# since the Rattle compiler is an unofficial build.
#
# From PowerShell, in this folder:
#   wsl -d Ubuntu -u root -- bash tools/wsl.sh 'COMMANDS'
#
# COMMANDS run in a Linux copy of this project, where the program is ./zx. Without any, this only
# builds. Files that they leave in out/ are copied back here.
set -euo pipefail
PROJECT=$(cd "$(dirname "$0")/.." && pwd)
WORK=/home/rattle/zx-rattle
mkdir -p "$WORK/out"
for part in src roms tests games; do
  rm -rf "${WORK:?}/$part"
  if [ -d "$PROJECT/$part" ]; then cp -r "$PROJECT/$part" "$WORK/$part"; fi
done
chown -R rattle:rattle "$WORK"

cat >/usr/local/lib/zx-inner.sh <<'EOF'
set -euo pipefail
cd /home/rattle/zx-rattle
R=/home/rattle/src/rattle
if [ ! -x zx ] || ! cmp -s <(cat src/*) built-from; then
  libraries=$(for c in core os access heap global alloc std; do echo "$c=$R/bazel-bin/library/$c/$c.rti"; done)
  rm -f zx
  $R/build/rattle build --unproved -O3 --crate-name zx --output zx \
    --library-crates core,os,access,heap,global,alloc,std $libraries zx=src/main.rs,core,std
  cat src/* >built-from
  echo "built zx"
fi
eval "$1"
EOF

status=0
unshare -m --propagation private bash -c '
  cd /
  for m in $(awk "\$2 ~ /^\/mnt\/[a-z]\$/ {print \$2}" /proc/mounts); do umount -l "$m"; done
  if ls /mnt/c 2>/dev/null | grep -q .; then echo "the C: drive is still visible" >&2; exit 1; fi
  exec setpriv --reuid=rattle --regid=rattle --init-groups --no-new-privs \
    env -i HOME=/home/rattle USER=rattle LANG=C.UTF-8 PATH=/usr/local/bin:/usr/bin:/bin \
    bash /usr/local/lib/zx-inner.sh "$1"' _ "${1:-true}" || status=$?
if ls "$WORK"/out/* >/dev/null 2>&1; then
  mkdir -p "$PROJECT/out"
  cp "$WORK"/out/* "$PROJECT/out/"
fi
exit $status
