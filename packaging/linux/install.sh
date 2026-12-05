#!/bin/sh
# Installs Fluidcraft for the user who runs it, with no admin rights (docs/adr/0019).
# The README's install command runs it:
#
#   wget -qO- https://github.com/daggerboardco/fluidcraft/releases/download/v<version>/install.sh | sh
#
# It reads the newest release's file list (latest.json) over HTTPS, checks its
# ML-DSA-87 signature when this system's OpenSSL can (3.5 or newer), downloads the
# AppImage, checks its size and SHA-256 against the list, and only then marks it executable
# and puts it in place as ~/Applications/Fluidcraft.AppImage. The app's update
# button replaces that same file. It then writes the menu entry and the icon under
# the user's data folder, and checks for the FUSE helper the AppImage needs.
# Running it again installs the newest release in the same place.
#
# This file is a template: scripts/install_script.py puts in where the newest
# release is, the update key and the icon, and writes the release's install.sh.
# Nothing in the environment changes where it downloads from or which key it
# trusts: a test script is written with a test key and a test address instead.
# Downloads use curl when it is there, else wget (Ubuntu's desktop has wget and
# not curl). Either way a redirect must stay on https, at most 5 are followed, and
# a download stops past the size the release lists.
#
# Everything runs inside main, called on the last line, so a download that stops
# halfway runs nothing.

set -u

RELEASES=@RELEASES@
MANIFEST_LIMIT=1048576
SIGNATURE_LIMIT=16384

release_key() {
	cat <<'FLUIDCRAFT_KEY'
@UPDATE_KEY@
FLUIDCRAFT_KEY
}

icon_svg() {
	cat <<'FLUIDCRAFT_ICON'
@ICON_SVG@
FLUIDCRAFT_ICON
}

say() {
	printf '%s\n' "$@"
}

refuse() {
	printf '%s\n' "$@" "Nothing was installed or changed." >&2
	exit 1
}

# The checks of a web address shared by the release folder and the download:
# https, or plain http only to this computer (tests), and no odd characters.
URL_CHECK='
function allowed_url(u) {
	if (u !~ /^[A-Za-z0-9._~:\/?#@!$&()*+,;=%[\]-]+$/) return 0
	if (u ~ /^https:\/\/[^\/@]+(\/|$)/) return 1
	return u ~ /^http:\/\/(127\.0\.0\.1|localhost|\[::1\])(:[0-9]+)?(\/|$)/
}'

check_release_url() {
	awk -v u="$1" "$URL_CHECK"'
		BEGIN { exit !allowed_url(u) }' </dev/null
}

# Reads latest.json (a JSON object) and prints one line, tab-separated:
#   ok <version> <name> <url> <sha256> <size>   for the first download named *.AppImage
#   error <what is wrong>
read_manifest() {
	awk -v file="$1" "$URL_CHECK"'
	function fail(m) { print "error\t" m; failed = 1; exit 1 }
	function space() { while (pos <= n && index(" \t\r\n", substr(s, pos, 1))) pos++ }
	function next_char() { space(); return substr(s, pos, 1) }
	function expect(c) { if (next_char() != c) fail("it is not valid JSON"); pos++ }
	function text(   out, c) {
		expect("\"")
		out = ""
		while (pos <= n) {
			c = substr(s, pos, 1)
			if (c == "\\") { out = out c substr(s, pos + 1, 1); pos += 2; continue }
			if (c == "\"") { pos++; return out }
			out = out c
			pos++
		}
		fail("it is not valid JSON")
	}
	function value(path, depth,   c, key, index_, start) {
		if (failed) return
		if (depth > 32) fail("it is nested too deeply")
		c = next_char()
		if (c == "{") {
			pos++
			if (next_char() == "}") { pos++; return }
			while (!failed) {
				key = text()
				expect(":")
				value(path "/" key, depth + 1)
				c = next_char(); pos++
				if (c == "}") return
				if (c != ",") fail("it is not valid JSON")
			}
			return
		}
		if (c == "[") {
			pos++
			if (next_char() == "]") { pos++; return }
			index_ = 0
			while (!failed) {
				value(path "/" index_, depth + 1)
				index_++
				c = next_char(); pos++
				if (c == "]") return
				if (c != ",") fail("it is not valid JSON")
			}
			return
		}
		if (c == "\"") { found[path] = text(); kind[path] = "text"; return }
		start = pos
		while (pos <= n && index("0123456789+-.eEtruefalsn", substr(s, pos, 1))) pos++
		if (pos == start) fail("it is not valid JSON")
		found[path] = substr(s, start, pos - start); kind[path] = "number"
	}
	BEGIN {
		while ((getline line < file) > 0) s = s line "\n"
		n = length(s); pos = 1
		if (next_char() != "{") fail("it is not a JSON object")
		value("", 0)
		if (failed) exit 1
		space()
		if (pos <= n) fail("it is not valid JSON")
		if (found["/format"] != "1" || kind["/format"] != "number") fail("its format is not 1")
		version = found["/version"]
		if (kind["/version"] != "text" || version !~ /^[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.+-]+)?$/)
			fail("its version is not a version number")
		for (i = 0; ("/downloads/" i "/name") in found; i++) {
			name = found["/downloads/" i "/name"]
			if (name ~ /\.AppImage$/) break
		}
		if (!(("/downloads/" i "/name") in found)) fail("it lists no AppImage")
		url = found["/downloads/" i "/url"]
		sha = found["/downloads/" i "/sha256"]
		size = found["/downloads/" i "/size"]
		if (name !~ /^[A-Za-z0-9][A-Za-z0-9._+-]*$/) fail("the AppImage name " name " is not a plain file name")
		if (!allowed_url(url)) fail("the AppImage address is not https")
		if (substr(url, length(url) - length(name)) != "/" name) fail("the AppImage address does not end in its name")
		if (length(sha) != 64 || sha !~ /^[0-9a-f]+$/) fail("the AppImage SHA-256 is not 64 hex digits")
		if (kind["/downloads/" i "/size"] != "number" || size !~ /^[0-9]+$/ || length(size) > 10 || size + 0 < 1 || size + 0 > 2147483648)
			fail("the AppImage size is not a size")
		print "ok\t" version "\t" name "\t" url "\t" sha "\t" size
	}' </dev/null
}

MAX_REDIRECTS=5

# fetch <url> <file> <limit in bytes>: downloads <url> into <file>. Redirects
# are followed only to the same kind of address (https stays https), at most
# MAX_REDIRECTS of them. Returns 63 when the download is larger than the limit,
# another non-zero status on any other failure.
fetch() {
	if command -v curl >/dev/null 2>&1; then
		case "$1" in
		https://*) proto=https ;;
		*) proto=http ;;
		esac
		curl -q --fail --silent --show-error --location --max-redirs "$MAX_REDIRECTS" \
			--retry 3 --proto "=$proto" --proto-redir "=$proto" \
			--max-filesize "$3" --output "$2" -- "$1"
	else
		fetch_with_wget "$@"
	fi
}

# The same with GNU Wget, which can't be told to keep a single file's redirects
# on https or to stop at a size: it is asked for one address at a time
# (--max-redirect=0), this follows each redirect after checking where it goes,
# and head stops the download one byte past the limit.
fetch_with_wget() {
	address=$1
	scheme=${1%%:*}
	hops=0
	while :; do
		{
			wget --no-config --quiet --server-response --max-redirect=0 --tries=3 \
				--output-document=- -- "$address" 2>"$work/wget.log"
			echo $? >"$work/wget.status"
		} | head -c "$(($3 + 1))" >"$2"
		if [ "$(file_size "$2")" -gt "$3" ]; then
			return 63
		fi
		status=$(cat "$work/wget.status")
		[ "$status" = 0 ] && return 0
		# wget exits 8 for any answer other than success, a redirect among them:
		# --server-response printed the headers of each answer, the last one last.
		location=$(awk '
			/^  HTTP\// { code = $2; location = "" }
			tolower($0) ~ /^  location: / { location = substr($0, 13) }
			END { if (code ~ /^30[12378]$/) print location }' "$work/wget.log")
		if [ "$status" != 8 ] || [ -z "$location" ]; then
			awk -v a="$address" '/^  HTTP\// { line = substr($0, 3) }
				END { if (line != "") print "The server answered " line " for " a "." }' \
				"$work/wget.log" >&2
			return 1
		fi
		hops=$((hops + 1))
		if [ "$hops" -gt "$MAX_REDIRECTS" ]; then
			say "The server sent the download on more than $MAX_REDIRECTS times, so it was stopped." >&2
			return 1
		fi
		case "$location" in
		//*) location="$scheme:$location" ;;
		/*) location="$(printf '%s' "$address" | sed 's|^\([a-z]*://[^/]*\).*|\1|')$location" ;;
		esac
		case "$location" in
		"$scheme"://*) ;;
		*) location= ;;
		esac
		if [ -z "$location" ] || ! check_release_url "$location"; then
			say "The server sent the download on to an address that isn't $scheme, so it was stopped." >&2
			return 1
		fi
		address=$location
	done
}

# The download size as the app shows it: 14.9 MB, 512 kB, 900 bytes.
size_label() {
	awk -v b="$1" 'BEGIN {
		if (b >= 1000000) printf "%.1f MB", b / 1e6
		else if (b >= 1000) printf "%.0f kB", b / 1e3
		else printf "%d bytes", b
	}' </dev/null
}

file_size() {
	wc -c <"$1" | tr -d ' '
}

# Whether this system has a FUSE helper the AppImage can mount itself with: an
# fusermount3 or fusermount on PATH, owned by root and setuid, as the AppImage
# runtime looks for.
has_fuse_helper() {
	old_ifs=$IFS
	IFS=:
	set -f
	for dir in $PATH; do
		for helper in "$dir/fusermount3" "$dir/fusermount"; do
			if [ -f "$helper" ] &&
				[ -n "$(find -L "$helper" -prune -user 0 -perm -4000 2>/dev/null)" ]; then
				IFS=$old_ifs
				set +f
				return 0
			fi
		done
	done
	IFS=$old_ifs
	set +f
	return 1
}

# A value for the menu entry's Exec key: the path in double quotes, with the
# characters the desktop entry rules reserve escaped.
exec_value() {
	printf '"%s"' "$(printf '%s' "$1" | sed -e 's/[\\"`$]/\\&/g' -e 's/\\/\\\\/g')"
}

menu_entry() {
	cat <<EOF
[Desktop Entry]
Type=Application
Name=Fluidcraft
GenericName=Fluid flow simulation
Comment=Simulate fluid flow with OpenFOAM
Exec=$(exec_value "$1")
Icon=$(printf '%s' "$2" | sed -e 's/\\/\\\\/g')
Terminal=false
Categories=Science;Physics;Engineering;
Keywords=CFD;OpenFOAM;flow;simulation;
EOF
}

# refuse_link <path>: stops if a link or something other than a file is where a
# file will be written.
refuse_link() {
	if [ -L "$1" ] || { [ -e "$1" ] && [ ! -f "$1" ]; }; then
		refuse "$1 is a link or not a file, so it wasn't replaced." \
			"Move it away and run the install again."
	fi
}

# put_file <path> <command…>: writes the command's output next to <path>, then
# renames it into place.
put_file() {
	target=$1
	shift
	mkdir -p -- "$(dirname -- "$target")" || return 1
	refuse_link "$target"
	part=$(mktemp "$(dirname -- "$target")/.fluidcraft.XXXXXX") || return 1
	if "$@" >"$part" && chmod 644 -- "$part" && mv -f -- "$part" "$target"; then
		part=
		return 0
	fi
	return 1
}

cleanup() {
	[ -n "${work:-}" ] && rm -rf -- "$work"
	[ -n "${part:-}" ] && rm -f -- "$part"
	return 0
}

main() {
	# Nothing below reads the script's own input.
	exec </dev/null
	work=
	part=
	trap cleanup EXIT
	trap 'exit 130' HUP INT TERM

	if [ "$(id -u)" = 0 ]; then
		refuse "Run this as yourself, without sudo: it installs Fluidcraft for one user and needs no admin rights."
	fi
	machine=$(uname -m)
	if [ "$machine" != x86_64 ]; then
		refuse "Fluidcraft for Linux runs on 64-bit Intel and AMD processors (x86_64); this computer has $machine."
	fi
	case "${HOME:-}" in
	/*) ;;
	*) refuse "Your home folder isn't set (HOME), so there is nowhere to install Fluidcraft." ;;
	esac
	# GLib's menus look for the program before they turn %% back into %.
	case "$HOME" in
	*'
'* | *%*) refuse "Your home folder's name has a line break or a %, which a menu entry can't hold." ;;
	esac
	if ! command -v curl >/dev/null 2>&1 && ! command -v wget >/dev/null 2>&1; then
		refuse "Downloading needs wget or curl, and this system has neither." \
			"Someone with admin rights can add one with: sudo apt install wget"
	fi

	releases=$RELEASES
	if ! check_release_url "$releases"; then
		refuse "This install script's release address $releases isn't https." \
			"Download the install command again from Fluidcraft's README."
	fi

	work=$(mktemp -d) || refuse "Couldn't make a temporary folder."
	if ! fetch "$releases/latest.json" "$work/latest.json" "$MANIFEST_LIMIT"; then
		refuse "Couldn't download the release's file list from $releases/latest.json." \
			"Check your internet connection and try again."
	fi
	if [ "$(file_size "$work/latest.json")" -gt "$MANIFEST_LIMIT" ]; then
		refuse "The release's file list (latest.json) is larger than 1 MiB, so it wasn't read."
	fi

	# The signature, checked before anything in latest.json is read.
	key="$work/key.pem"
	release_key >"$key"
	if ! grep -q 'BEGIN PUBLIC KEY' "$key"; then
		refuse "This install script holds no release key, so it can't check the release." \
			"Download the install command again from Fluidcraft's README."
	fi
	signature=
	if command -v openssl >/dev/null 2>&1 &&
		openssl list -signature-algorithms 2>/dev/null | grep -q 'ML-DSA-87'; then
		if ! fetch "$releases/latest.json.sig" "$work/latest.json.sig" "$SIGNATURE_LIMIT"; then
			refuse "Couldn't download the release's signature (latest.json.sig)."
		fi
		if ! openssl pkeyutl -verify -pubin -inkey "$key" -rawin \
			-in "$work/latest.json" -sigfile "$work/latest.json.sig" >/dev/null 2>&1; then
			refuse "The release's file list (latest.json) doesn't match its signature, so it may have been changed after it was signed."
		fi
		signature=checked
	else
		if command -v openssl >/dev/null 2>&1; then
			have="OpenSSL $(openssl version 2>/dev/null | awk '{ print $2 }')"
		else
			have="no OpenSSL"
		fi
		# Said before the download, where it is seen, and again at the end.
		unchecked="The release's signature wasn't checked: that needs OpenSSL 3.5 or newer, and this system has $have."
		say "$unchecked" ""
	fi

	listed=$(read_manifest "$work/latest.json")
	old_ifs=$IFS
	IFS='	'
	set -f
	# shellcheck disable=SC2086 # split on tabs on purpose
	set -- $listed
	IFS=$old_ifs
	set +f
	if [ "${1:-}" != ok ] || [ $# -ne 6 ]; then
		reason=${2:-}
		[ -n "$reason" ] || reason="it couldn't be read"
		refuse "The release's file list (latest.json) can't be used: $reason."
	fi
	version=$2 url=$4 sha256=$5 size=$6

	folder="$HOME/Applications"
	image="$folder/Fluidcraft.AppImage"
	mkdir -p -- "$folder" || refuse "Couldn't make the folder $folder."
	refuse_link "$image"
	part=$(mktemp "$folder/.Fluidcraft.AppImage.XXXXXX") || refuse "Couldn't write in $folder."
	say "Downloading Fluidcraft $version ($(size_label "$size"))…"
	fetch "$url" "$part" "$size"
	fetched=$?
	if [ "$fetched" = 63 ]; then
		refuse "The download is larger than the size the release lists for it, so it was stopped and deleted."
	elif [ "$fetched" != 0 ]; then
		refuse "Couldn't download $url." "Check your internet connection and try again."
	fi
	# The sum is read from standard input: for a file name with a backslash,
	# sha256sum puts a backslash in front of the sum.
	if [ "$(file_size "$part")" != "$size" ] ||
		[ "$(sha256sum <"$part" | awk '{ print $1 }')" != "$sha256" ]; then
		refuse "The download didn't match the SHA-256 in the release's file list, so it was deleted."
	fi
	if ! chmod 755 -- "$part" || ! mv -f -- "$part" "$image"; then
		refuse "Couldn't put the AppImage in place as $image."
	fi
	part=

	data=${XDG_DATA_HOME:-}
	case "$data" in
	/*) ;;
	*) data="$HOME/.local/share" ;;
	esac
	icon="$data/icons/hicolor/scalable/apps/fluidcraft.svg"
	entry="$data/applications/fluidcraft.desktop"
	if ! put_file "$icon" icon_svg || ! put_file "$entry" menu_entry "$image" "$icon"; then
		printf '%s\n' "Fluidcraft $version is installed as $image, but its menu entry couldn't be written in $data." >&2
		exit 1
	fi
	if command -v update-desktop-database >/dev/null 2>&1; then
		update-desktop-database -q "$data/applications" >/dev/null 2>&1 || :
	fi

	if [ "$signature" = checked ]; then
		say "Checked the release's signature."
	else
		say "" "$unchecked" \
			"The download was checked against the SHA-256 checksum in the release's file list, which came over HTTPS." ""
	fi
	say "Fluidcraft $version is installed as $image." \
		"Start it from your applications menu. Help → Check for updates… keeps it up to date."
	if ! has_fuse_helper; then
		say "" \
			"Fluidcraft can't start yet: it needs FUSE, and this system has no FUSE helper" \
			"(a setuid fusermount3 or fusermount). Someone with admin rights can add it with:" \
			"    sudo apt install fuse3" \
			"Until then, start Fluidcraft from a terminal with:" \
			"    \"$image\" --appimage-extract-and-run" \
			"which unpacks it into a temporary folder each time, so it starts more slowly."
	fi
}

main "$@"
