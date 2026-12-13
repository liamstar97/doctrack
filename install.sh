#!/bin/sh
set -eu

DEFAULT_RELEASE_BASE="https://github.com/Imminent-Latency/doctrack/releases"
REPO_GIT_URL="https://github.com/Imminent-Latency/doctrack.git"

print_help() {
  cat <<'EOF'
doctrack single-command installer (POSIX sh)

USAGE:
    curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh
    curl -fsSL https://raw.githubusercontent.com/Imminent-Latency/doctrack/main/install.sh | sh -s -- [OPTIONS]

OPTIONS:
    -g, --global        Install the Agent Skill into ~/.agents/skills/doctrack/
                        (default: ./.agents/skills/doctrack/ in current directory)
    --no-lsp            Skip installing doctrack-lsp
    --binaries-only     Install binaries only (skip installing the Agent Skill)
    --bin-dir <DIR>     Install directory for binaries (default: ~/.local/bin)
    --version <TAG>     Install a specific release tag (default: latest release;
                        falls back to the newest vX.Y.Z git tag when the
                        GitHub "latest release" redirect cannot be resolved)
    --force             Replace an existing symlinked skill directory
    -h, --help          Show this help message

ENVIRONMENT:
    DOCTRACK_INSTALL_DIR        Override default ~/.local/bin install directory
    DOCTRACK_VERSION            Pin release tag
    DOCTRACK_GLOBAL             Set to 1/true for global skill install
    DOCTRACK_NO_LSP             Set to 1/true to skip doctrack-lsp
    DOCTRACK_BINARIES_ONLY      Set to 1/true to skip skill installation
    DOCTRACK_RELEASE_BASE_URL   Override GitHub Releases base URL
EOF
}

is_truthy() {
  case "${1:-}" in
    1|true|TRUE|yes|YES|on|ON) return 0 ;;
    *) return 1 ;;
  esac
}

GLOBAL=0
NO_LSP=0
BINARIES_ONLY=0
FORCE=0
BIN_DIR="${DOCTRACK_INSTALL_DIR:-$HOME/.local/bin}"
VERSION="${DOCTRACK_VERSION:-}"
BASE_URL="${DOCTRACK_RELEASE_BASE_URL:-$DEFAULT_RELEASE_BASE}"
BASE_URL="${BASE_URL%/}"

if is_truthy "${DOCTRACK_GLOBAL:-}"; then GLOBAL=1; fi
if is_truthy "${DOCTRACK_NO_LSP:-}"; then NO_LSP=1; fi
if is_truthy "${DOCTRACK_BINARIES_ONLY:-}"; then BINARIES_ONLY=1; fi

while [ "$#" -gt 0 ]; do
  case "$1" in
    -g|--global)
      GLOBAL=1
      shift
      ;;
    --no-lsp)
      NO_LSP=1
      shift
      ;;
    --binaries-only)
      BINARIES_ONLY=1
      shift
      ;;
    --force)
      FORCE=1
      shift
      ;;
    --bin-dir)
      if [ "$#" -lt 2 ] || [ -z "$2" ]; then
        echo "install.sh: --bin-dir requires a directory path" >&2
        exit 1
      fi
      BIN_DIR="$2"
      shift 2
      ;;
    --version)
      if [ "$#" -lt 2 ] || [ -z "$2" ]; then
        echo "install.sh: --version requires a release tag" >&2
        exit 1
      fi
      VERSION="$2"
      shift 2
      ;;
    -h|--help)
      print_help
      exit 0
      ;;
    *)
      echo "install.sh: unknown option: $1" >&2
      exit 1
      ;;
  esac
done

detect_target() {
  os="$(uname -s)"
  arch="$(uname -m)"
  case "$os" in
    Darwin)
      case "$arch" in
        arm64|aarch64)
          printf '%s' "aarch64-apple-darwin"
          return 0
          ;;
        x86_64|amd64)
          if command -v sysctl >/dev/null 2>&1 && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
            printf '%s' "aarch64-apple-darwin"
          else
            printf '%s' "x86_64-apple-darwin"
          fi
          return 0
          ;;
      esac
      ;;
    Linux)
      if [ -f /etc/alpine-release ]; then
        return 1
      fi
      if command -v ldd >/dev/null 2>&1 && ldd --version 2>&1 | grep -qi musl; then
        return 1
      fi
      case "$arch" in
        x86_64|amd64)
          printf '%s' "x86_64-unknown-linux-gnu"
          return 0
          ;;
        aarch64|arm64)
          printf '%s' "aarch64-unknown-linux-gnu"
          return 0
          ;;
      esac
      ;;
  esac
  return 1
}

compute_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print tolower($1)}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print tolower($1)}'
  else
    echo "install.sh: neither sha256sum nor shasum found on PATH" >&2
    exit 1
  fi
}

cargo_fallback() {
  if ! command -v cargo >/dev/null 2>&1; then
    echo "install.sh: no prebuilt release available for this system and cargo is not installed." >&2
    exit 1
  fi
  echo "Falling back to building from source via cargo install..."
  cargo install --git "$REPO_GIT_URL" doctrack --force
  if [ "$NO_LSP" -eq 0 ]; then
    cargo install --git "$REPO_GIT_URL" dt-lsp --force
  fi
  BIN_DIR="${CARGO_HOME:-$HOME/.cargo}/bin"
}

atomic_install_bin() {
  src="$1"
  dest_dir="$2"
  name="$3"
  mkdir -p "$dest_dir"
  tmp="$dest_dir/.${name}.tmp.$$"
  cp "$src" "$tmp"
  chmod 755 "$tmp"
  mv -f "$tmp" "$dest_dir/$name"
}

check_path_guidance() {
  cli_path="$BIN_DIR/doctrack"
  found_in_path=0
  shadowed=""

  old_ifs="$IFS"
  IFS=':'
  for entry in ${PATH:-}; do
    [ -z "$entry" ] && continue
    if [ "$entry" = "$BIN_DIR" ]; then
      found_in_path=1
      break
    fi
    if [ -x "$entry/doctrack" ] && [ -z "$shadowed" ]; then
      shadowed="$entry/doctrack"
    fi
  done
  IFS="$old_ifs"

  if [ -n "$shadowed" ]; then
    printf '\nWarning: %s appears earlier in PATH and may shadow %s.\n' "$shadowed" "$cli_path"
  fi

  if [ "$found_in_path" -eq 0 ]; then
    # Check remaining PATH entries too in case BIN_DIR is not in PATH at all
    printf '\nNote: %s is not currently on your PATH.\n' "$BIN_DIR"
    printf 'Add it to your shell profile:\n  export PATH="%s:$PATH"\n' "$BIN_DIR"
  fi
}

# Newest stable vX.Y.Z tag of the doctrack repository, via the git protocol.
# Used when the GitHub "latest release" redirect is unreachable (for example a
# proxy that blocks release pages but still serves git and release downloads).
latest_tag_from_git() {
  command -v git >/dev/null 2>&1 || return 1
  git ls-remote --tags --refs "$REPO_GIT_URL" 2>/dev/null | awk '
    {
      ref = $2
      sub(/^refs\/tags\//, "", ref)
      if (ref ~ /^v[0-9]+\.[0-9]+\.[0-9]+$/) {
        split(substr(ref, 2), p, ".")
        key = sprintf("%010d.%010d.%010d", p[1], p[2], p[3])
        if (best == "" || key > best) { best = key; tag = ref }
      }
    }
    END { if (tag != "") print tag }
  '
}

INSTALL_VIA_CARGO=0
TARGET=""
if ! TARGET="$(detect_target)"; then
  INSTALL_VIA_CARGO=1
fi

if [ "$INSTALL_VIA_CARGO" -eq 1 ]; then
  cargo_fallback
else
  if ! command -v curl >/dev/null 2>&1; then
    echo "install.sh: curl is required to download prebuilt releases." >&2
    exit 1
  fi

  if [ -n "$VERSION" ]; then
    case "$VERSION" in
      v*) TAG="$VERSION" ;;
      *) TAG="v$VERSION" ;;
    esac
  else
    TAG=""
    EFFECTIVE_URL="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "${BASE_URL}/latest" 2>/dev/null || true)"
    EFFECTIVE_URL="${EFFECTIVE_URL%/}"
    case "$EFFECTIVE_URL" in
      */tag/*) TAG="${EFFECTIVE_URL##*/tag/}" ;;
    esac
    if [ -z "$TAG" ] && [ "$BASE_URL" = "$DEFAULT_RELEASE_BASE" ]; then
      TAG="$(latest_tag_from_git || true)"
      if [ -n "$TAG" ]; then
        echo "install.sh: could not resolve ${BASE_URL}/latest; using newest git tag ${TAG}" >&2
      fi
    fi
    if [ -z "$TAG" ]; then
      if command -v cargo >/dev/null 2>&1; then
        echo "install.sh: could not resolve latest GitHub Release tag; using cargo fallback." >&2
        cargo_fallback
        INSTALL_VIA_CARGO=1
      else
        echo "install.sh: failed to resolve latest release tag from ${BASE_URL}/latest" >&2
        exit 1
      fi
    fi
  fi

  if [ "$INSTALL_VIA_CARGO" -eq 0 ]; then
    FOLDER="doctrack-${TAG}-${TARGET}"
    ARCHIVE="${FOLDER}.tar.gz"
    ARCHIVE_URL="${BASE_URL}/download/${TAG}/${ARCHIVE}"
    CHECKSUMS_URL="${BASE_URL}/download/${TAG}/checksums.txt"

    TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/doctrack-install.XXXXXX")"
    trap 'rm -rf "$TMP_DIR"' EXIT INT TERM

    echo "Downloading ${ARCHIVE} (${TAG})..."
    curl -fsSL "$ARCHIVE_URL" -o "${TMP_DIR}/${ARCHIVE}"
    curl -fsSL "$CHECKSUMS_URL" -o "${TMP_DIR}/checksums.txt"

    EXPECTED_HASH="$(awk -v arch="$ARCHIVE" '
      {
        h = tolower($1)
        f = $2
        sub(/^\*/, "", f)
        if (f == arch || substr(f, length(f) - length(arch)) == "/" arch) {
          print h
          exit
        }
      }
    ' "${TMP_DIR}/checksums.txt")"

    if [ -z "$EXPECTED_HASH" ]; then
      echo "install.sh: ${ARCHIVE} not found in checksums.txt" >&2
      exit 1
    fi

    ACTUAL_HASH="$(compute_sha256 "${TMP_DIR}/${ARCHIVE}")"
    if [ "$ACTUAL_HASH" != "$EXPECTED_HASH" ]; then
      echo "install.sh: SHA256 mismatch for ${ARCHIVE} (expected ${EXPECTED_HASH}, got ${ACTUAL_HASH})" >&2
      exit 1
    fi

    mkdir -p "${TMP_DIR}/out"
    tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "${TMP_DIR}/out"

    atomic_install_bin "${TMP_DIR}/out/${FOLDER}/doctrack" "$BIN_DIR" "doctrack"
    if [ "$NO_LSP" -eq 0 ]; then
      atomic_install_bin "${TMP_DIR}/out/${FOLDER}/doctrack-lsp" "$BIN_DIR" "doctrack-lsp"
      echo "Installed doctrack and doctrack-lsp (${TAG}) into ${BIN_DIR}"
    else
      echo "Installed doctrack (${TAG}) into ${BIN_DIR}"
    fi
  fi
fi

if [ "$BINARIES_ONLY" -eq 0 ]; then
  if [ "$GLOBAL" -eq 1 ] && [ "$FORCE" -eq 1 ]; then
    "$BIN_DIR/doctrack" install-skill --global --force
  elif [ "$GLOBAL" -eq 1 ]; then
    "$BIN_DIR/doctrack" install-skill --global
  elif [ "$FORCE" -eq 1 ]; then
    "$BIN_DIR/doctrack" install-skill --force
  else
    "$BIN_DIR/doctrack" install-skill
  fi
fi

if [ -d .doctrack ]; then
  MIGRATE_RC=0
  "$BIN_DIR/doctrack" migrate --check >/dev/null 2>&1 || MIGRATE_RC=$?
  if [ "$MIGRATE_RC" -eq 1 ]; then
    printf '\nNote: Legacy v2/v3 doctrack layout detected in this project. Preview with: doctrack migrate --dry-run\n'
  fi
fi

check_path_guidance
