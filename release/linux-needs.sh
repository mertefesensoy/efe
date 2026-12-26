#!/usr/bin/env bash
# Checks what the finished Linux file needs from the system: no glibc above 2.31, and no
# library that START.txt doesn't promise. Usage:
#
#     bash release/linux-needs.sh <efe>
set -eu
limit=2.31
known="ld-linux-x86-64.so.2 libc.so.6 libdl.so.2 libgcc_s.so.1 libm.so.6 libpthread.so.0"

libraries=$(readelf --wide --dynamic "$1" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort)
versions=$(readelf --wide --version-info "$1" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu)
highest=$(echo "$versions" | tail -1)
echo "libraries: $(echo $libraries)"
echo "highest glibc: $highest (of $(echo $versions))"

# An empty list would mean that the reading failed, not that nothing is needed.
if [ -z "$libraries" ] || [ -z "$highest" ]; then
    echo "error: can't read what $1 needs"
    exit 1
fi
status=0
for library in $libraries; do
    case " $known " in
        *" $library "*) ;;
        *) echo "error: $library is new. Is it on every system that START.txt names?"; status=1 ;;
    esac
done
if [ "$(printf '%s\n' "$highest" "$limit" | sort -V | tail -1)" != "$limit" ]; then
    echo "error: it needs glibc $highest, and START.txt promises $limit"
    status=1
fi
exit $status
