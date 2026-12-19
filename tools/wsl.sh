#!/bin/bash
# Builds, proves and runs the emulator inside WSL, as the `rattle` user and with the Windows drives
# hidden, since the Rattle compiler is an unofficial build.
#
# From PowerShell, in this folder:
#   wsl -d Ubuntu -u root -- bash tools/wsl.sh 'COMMANDS'
#
# COMMANDS run in a Linux copy of this project, where the program is ./zx. Without any, this only
# builds. Files that they leave in out/ are copied back here. The first build also checks the proofs
# of Rattle's own logic and library, which takes a few minutes.
set -euo pipefail
PROJECT=$(cd "$(dirname "$0")/.." && pwd)
WORK=/home/rattle/zx-rattle
mkdir -p "$WORK/out"
for part in src roms tests games intro MODULE.bazel BUILD.bazel .bazelversion; do
  rm -rf "${WORK:?}/$part"
  if [ -e "$PROJECT/$part" ]; then cp -r "$PROJECT/$part" "$WORK/$part"; fi
done
chown -R rattle:rattle "$WORK"

cat >/usr/local/lib/zx-inner.sh <<'EOF'
set -euo pipefail
cd /home/rattle/zx-rattle
if [ ! -x zx ] || ! cmp -s <(cat src/* ./*.bazel) built-from; then
  rm -f zx
  # The server would outlive this script, and the next one couldn't use it.
  trap 'bazel shutdown' EXIT
  bazel build --noshow_progress //:zx 2>&1 | grep -v '^  bazel-bin/'
  cp -L bazel-bin/zx zx
  chmod u+w zx
  cat src/* ./*.bazel >built-from
  echo "built and proved zx"
  bazel shutdown
  trap - EXIT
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
