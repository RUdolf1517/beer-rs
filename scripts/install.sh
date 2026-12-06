#!/bin/sh
set -eu

fail() {
    printf 'beer-rs: %s\n' "$*" >&2
    exit 1
}

main() {
    case "$(uname -s):$(uname -m)" in
        Linux:x86_64 | Linux:amd64) ;;
        *) fail 'this installer supports Linux x86-64' ;;
    esac

    for command in curl tar sha256sum; do
        command -v "$command" >/dev/null 2>&1 || fail "$command is required"
    done

    install_dir="${HOME:?HOME is not set}/.local/bin"
    mkdir -p "$install_dir"
    staging=$(mktemp -d "$install_dir/.beer-rs-install.XXXXXX")
    trap 'rm -rf -- "$staging"' EXIT
    trap 'exit 1' HUP INT TERM

    release_url=${BEER_RS_BASE_URL:-https://github.com/RUdolf1517/beer-rs/releases/latest/download}
    release_url=${release_url%/}
    asset=beer-linux-x86_64.tar.gz
    curl -fsSL --retry 2 --connect-timeout 10 --max-time 120 "$release_url/checksums.txt" -o "$staging/checksums.txt"
    checksum=$(awk -v asset="$asset" '
        ($2 == asset || $2 == "*" asset) && length($1) == 64 && $1 ~ /^[[:xdigit:]]+$/ {
            print tolower($1)
            count++
        }
        END { if (count != 1) exit 1 }
    ' "$staging/checksums.txt") || fail "expected one SHA-256 entry for $asset"
    curl -fsSL --retry 2 --connect-timeout 10 --max-time 120 "$release_url/$asset" -o "$staging/$asset"
    (
        cd "$staging"
        printf '%s  %s\n' "$checksum" "$asset" | sha256sum -c - >/dev/null
    ) || fail "SHA-256 mismatch for $asset"

    tar -xOzf "$staging/$asset" beer-rs > "$staging/beer-rs"
    chmod 755 "$staging/beer-rs"
    version=$("$staging/beer-rs" --version)
    case "$version" in
        'beer-rs '*) ;;
        *) fail 'the downloaded executable did not identify itself as beer-rs' ;;
    esac

    mv -fT -- "$staging/beer-rs" "$install_dir/beer-rs"
    printf 'Installed %s in %s\n' "$version" "$install_dir"
    case ":${PATH:-}:" in
        *":$install_dir:"*) printf 'Run: beer-rs\n' ;;
        *) printf 'Run: "%s/beer-rs"\n' "$install_dir" ;;
    esac
}

main "$@"
