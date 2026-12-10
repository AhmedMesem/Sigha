#!/usr/bin/env bash
# The one place a published file's name is spelled.
#
#   tools/asset-name.sh --version 0.1.0 --commit 75820fa --os linux \
#                       --binary dist/sigha --ext tar.gz
#   -> sigha-0.1.0-75820fa-linux-x86_64.tar.gz
#
# Why a script and not a line in each workflow: the same file was named in five
# places, in four conventions, and one release page showed all four at once
# (sigha-0.1.0-1.x86_64.rpm, sigha_0.1.0_amd64.deb, sigha-0.1.0-x86_64.AppImage,
# sigha-0.1.0-macos.dmg, sigha.exe). A release is one address with one set of
# names, so the string is written down once, here, and every workflow asks for
# it. Changing the spelling - the order of the fields, the separator, a commit
# in the name - is a change to the one line that builds `name` below, and the
# workflows that call this script need no change at all.
#
# The architecture is read out of the file the name describes - an ELF's
# e_machine, a PE's Machine, a Mach-O's cputype - and never taken from a
# variable, a job name or the runner the build happened on. The reason is the
# cost of being wrong: a published name with the wrong architecture is a person
# downloading the wrong binary and finding out when it will not start, on a
# machine that may have no other way to tell. So a header this cannot read is an
# error that fails the build, not a guess. That is how the macOS dmg came to be
# published with no architecture at all: nobody had looked inside it.
#
# The name carries the build's short commit, and that is on purpose. The preview
# release keeps one tag and one address, and a landing replaces the files behind
# it. Under a name that never changed, `--clobber` replaced an asset in place and
# GitHub's asset CDN went on serving the previous object for a window afterwards:
# measured 2026-12-10, the page said 7eee1787 and two downloads of the same URL
# both gave 1fb76fc6. A checksum that disagrees with the file is worse than a
# link that needs refreshing, because the person checking it concludes the file
# is broken rather than the cache. A name with the commit in it cannot be served
# from a cache that never saw it, the checksum always matches, and "which build
# is this?" is answered by the file name. The switch is `include_commit` below;
# the spelling of the name stays in the one line under it either way.
#
# Exit codes: 0 the name is on stdout; 1 the arguments do not make a name;
# 2 the file's header is not one this reads, or names an architecture that is
# neither x86_64 nor aarch64.

set -euo pipefail

die() {
  echo "asset-name: $*" >&2
  exit 1
}

usage() {
  cat >&2 <<'USAGE'
Usage:
  tools/asset-name.sh --version <version> --commit <short sha> \
                      --os <linux|macos|windows> \
                      --binary <file the name describes> --ext <extension>

Prints the published name on stdout, e.g.
  sigha-0.1.0-75820fa-linux-x86_64.tar.gz

--ext is written as it appears after the last dot: tar.gz, deb, rpm, AppImage,
dmg, exe, zip. The case is kept as given, because AppImage's is.
USAGE
}

# the bytes at an offset, as hex, with no separators: "3e00"
bytes() {
  od -An -tx1 -v -j "$2" -N "$3" "$1" 2>/dev/null | tr -d ' \n'
}

# bytes() into the named variable, with the length asserted, so a file shorter
# than the header it claims is refused by name instead of read as zeroes. It
# writes a variable rather than echoing a value because an `exit` inside a
# command substitution leaves the script running with an empty string.
read_into() {
  local target="$1" path="$2" skip="$3" length="$4" value
  value="$(bytes "$path" "$skip" "$length")"
  if [ "${#value}" -ne "$((2 * length))" ]; then
    echo "asset-name: $path is too short to carry a header: no $length bytes at offset $skip" >&2
    exit 2
  fi
  printf -v "$target" '%s' "$value"
}

# a little-endian run of bytes, in file order, as a decimal number: "f0000000" -> 240
le_to_dec() {
  local hex="$1" i value=0
  for ((i = 0; i < ${#hex}; i += 2)); do
    value=$((value | (16#${hex:i:2} << (4 * i))))
  done
  printf '%d\n' "$value"
}

# a big-endian run of bytes, in file order, as a decimal number: "0000000c" -> 12
be_to_dec() {
  local hex="$1" i value=0
  for ((i = 0; i < ${#hex}; i += 2)); do
    value=$((value * 256 + 16#${hex:i:2}))
  done
  printf '%d\n' "$value"
}

# A CPU number from any of the three headers to the one word a file name uses.
# The numbers are the headers' own, not a mapping this file invented: EM_X86_64
# 62, EM_AARCH64 183, CPU_TYPE_X86_64 0x01000007, CPU_TYPE_ARM64 0x0100000c,
# IMAGE_FILE_MACHINE_AMD64 0x8664, IMAGE_FILE_MACHINE_ARM64 0xaa64.
arch_of_number() {
  local kind="$1" number="$2" file="$3" label="$4"
  case "$kind:$number" in
    elf:62 | macho:16777223 | pe:34404) echo x86_64 ;;
    elf:183 | macho:16777228 | pe:43620) echo aarch64 ;;
    *)
      echo "asset-name: $file is $label file for CPU $number, which is not x86_64 or aarch64; a name for it would be a guess" >&2
      exit 2
      ;;
  esac
}

arch_of() {
  local file="$1" magic data machine lfanew signature count i offset cpu first same
  [ -f "$file" ] || die "$file is not a file"
  read_into magic "$file" 0 4
  case "$magic" in
    7f454c46)
      # ELF: e_ident[5] is 1 for little-endian and 2 for big-endian; e_machine is
      # at offset 18 either way, and only the byte order of the value changes.
      read_into data "$file" 5 1
      read_into machine "$file" 18 2
      case "$data" in
        01) arch_of_number elf "$(le_to_dec "$machine")" "$file" an ELF ;;
        02) arch_of_number elf "$(be_to_dec "$machine")" "$file" an ELF ;;
        *) echo "asset-name: $file is an ELF whose e_ident[5] is $data, neither little- nor big-endian" >&2; exit 2 ;;
      esac
      ;;
    4d5a*)
      # PE: the DOS header's e_lfanew at 0x3c points at the PE signature, and the
      # Machine field is the two bytes after that signature.
      read_into lfanew "$file" 60 4
      lfanew="$(le_to_dec "$lfanew")"
      read_into signature "$file" "$lfanew" 4
      [ "$signature" = "50450000" ] || { echo "asset-name: $file starts with MZ but there is no PE signature at $lfanew" >&2; exit 2; }
      read_into machine "$file" $((lfanew + 4)) 2
      arch_of_number pe "$(le_to_dec "$machine")" "$file" a PE
      ;;
    cffaedfe | cefaedfe)
      # Mach-O, thin: cputype is the four bytes after the magic, little-endian in
      # both the 64-bit and the 32-bit form.
      read_into machine "$file" 4 4
      arch_of_number macho "$(le_to_dec "$machine")" "$file" a Mach-O
      ;;
    cafebabe)
      # Mach-O, fat. One name cannot describe two slices, so a universal binary is
      # called universal; a fat file whose slices are all one architecture is
      # called by that architecture, which is what it is.
      read_into count "$file" 4 4
      count="$(be_to_dec "$count")"
      first=""
      same=1
      for ((i = 0; i < count; i++)); do
        offset=$((8 + 20 * i))
        read_into cpu "$file" "$offset" 4
        cpu="$(be_to_dec "$cpu")"
        if [ -z "$first" ]; then
          first="$cpu"
        elif [ "$cpu" != "$first" ]; then
          same=0
        fi
      done
      if [ "$same" = "1" ]; then
        arch_of_number macho "$first" "$file" a Mach-O
      else
        echo universal
      fi
      ;;
    *)
      echo "asset-name: $file starts with $magic, which is not an ELF, a PE or a Mach-O header, so its architecture cannot be read" >&2
      exit 2
      ;;
  esac
}

version=""
commit=""
os=""
binary=""
ext=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version) version="${2-}"; shift 2 ;;
    --commit) commit="${2-}"; shift 2 ;;
    --os) os="${2-}"; shift 2 ;;
    --binary) binary="${2-}"; shift 2 ;;
    --ext) ext="${2-}"; shift 2 ;;
    -h | --help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

# THE SWITCH. `yes` puts the build's short commit in the published name, which is
# what keeps a fixed address from serving a replaced file out of a cache.
#
# `yes` is the default and the sha is the scheme, not a trial: this is here so the
# whole repository can go back to the version-only name with one word if it ever
# has to, not as a knob to turn off when a build is failing. A landing that cannot
# publish has a cause, and a name that stops saying which build it is does not fix
# one.
include_commit=yes

[ -n "$version" ] || die "--version is required"
[ -n "$os" ] || die "--os is required"
[ -n "$binary" ] || die "--binary is required"
[ -n "$ext" ] || die "--ext is required"
case "$version" in
  [0-9]*) ;;
  *) die "--version '$version' does not start with a digit; the name would not sort with the other releases" ;;
esac
case "$version" in
  */* | *' '*) die "--version '$version' is not one path segment" ;;
esac
case "$os" in
  linux | macos | windows) ;;
  *) die "--os '$os' is not one of linux, macos, windows; a fourth one would be a fourth convention" ;;
esac
case "$ext" in
  */* | *' '*) die "--ext '$ext' is not an extension" ;;
esac
if [ "$include_commit" = "yes" ]; then
  [ -n "$commit" ] || die "--commit is required while the name carries the build's commit"
  case "$commit" in
    *[!0-9a-f]*) die "--commit '$commit' is not lowercase hex" ;;
  esac
  [ "${#commit}" -ge 4 ] || die "--commit '$commit' is shorter than four hex digits, so it does not name a commit"
fi

arch="$(arch_of "$binary")"

# THE NAME. Every published file is called this. This is the only line in the
# repository that spells it: the stem (the program, the version, and the commit
# when the switch above says so), then the operating system, the architecture
# read out of the file, and the extension.
program=sigha
stem="${program}-${version}"
if [ "$include_commit" = "yes" ]; then
  stem="${stem}-${commit}"
fi
name="${stem}-${os}-${arch}.${ext}"

printf '%s\n' "$name"
