#!/bin/bash
# check-libraries.sh OPENFOAM_DIR
#
# Checks that every program and library in an OpenFOAM tree finds the
# libraries it links, with the library folders its etc/bashrc puts on the
# path: openmpi-system, then lib, then the stubs in lib/dummy. A library
# Arch doesn't provide, or a version of one older than the build needs,
# fails the check and names the file and the library. Arch is rolling, so
# this runs when the package is built (docs/adr/0018).
set -u
root=${1:?usage: check-libraries.sh OPENFOAM_DIR}
lib="$root/platforms/linux64GccDPInt32Opt/lib"
if [ ! -d "$lib" ]; then
  echo "check-libraries: $lib is missing" >&2
  exit 2
fi
export LD_LIBRARY_PATH="$lib/openmpi-system:$lib:$lib/dummy"
checked=0
failed=0
while IFS= read -r -d '' file; do
  # Only ELF files: the tree also holds scripts.
  [ "$(head -c 4 "$file" | od -An -tx1 | tr -d ' \n')" = 7f454c46 ] || continue
  checked=$((checked + 1))
  missing=$(LC_ALL=C ldd "$file" 2>&1 | grep -F 'not found')
  if [ -n "$missing" ]; then
    failed=$((failed + 1))
    echo "${file#"$root"/}:" >&2
    printf '%s\n' "$missing" | sed 's/^[[:space:]]*/    /' >&2
  fi
done < <(find "$root/platforms" "$root/bin" -type f -print0)
if [ "$checked" = 0 ]; then
  echo "check-libraries: no programs or libraries under $root" >&2
  exit 2
fi
if [ "$failed" != 0 ]; then
  echo "check-libraries: $failed of $checked files need libraries this system doesn't have." >&2
  echo "check-libraries: Arch's packages have changed since this package was made; it needs a new release." >&2
  exit 1
fi
echo "check-libraries: all $checked programs and libraries find their libraries."
