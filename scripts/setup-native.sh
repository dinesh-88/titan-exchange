#!/usr/bin/env bash
# Native, non-Docker development setup. Ubuntu/Debian, local Linux filesystem.
set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
ACTION="${1:-setup}"
PORT=55432
STATE="${TITAN_NATIVE_DIR:-$ROOT/.titan-native}"
PG_BIN_OVERRIDE="${PG_BIN:-}"
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

die() { printf 'error: %s\n' "$*" >&2; exit 1; }
log() { printf '\n==> %s\n' "$*"; }
usage() {
    cat <<'HELP'
Usage: scripts/setup-native.sh [setup|start|stop|status|test|psql]
  setup   Install missing dependencies, initialize/start private PostgreSQL,
          apply migrations, run SQL smoke tests and Rust tests/Clippy (default).
  start   Start an existing native cluster.
  stop    Stop the native cluster (preserves all data).
  status  Show cluster status.
  test    Run SQL smoke tests and Rust quality checks against the native stack.
  psql    Open an interactive connection to the titan development database.

Environment:
  TITAN_NATIVE_DIR  Dedicated data directory (default: .titan-native in repo).
  PG_BIN           PostgreSQL server binary directory (optional).
Ubuntu/Debian; run as a normal user with sudo available for missing OS packages.
No Docker, no TCP listener, no production credentials. PostgreSQL 14+.
HELP
}
case "$ACTION" in
    -h|--help|help) usage; exit 0 ;;
    setup|start|stop|status|test|psql) ;;
    *) usage >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || die "too many arguments"
[[ "$(uname -s)" == Linux ]] || die "native setup currently supports Linux only"
[[ "$EUID" -ne 0 ]] || die "run as your normal user, not root"
DB_USER="$(id -un)"

# Locate server binaries, not just the client. Existing clusters keep their major.
find_pg() {
    local candidate version required="" major
    if [[ -f "$STATE/pgdata/PG_VERSION" ]]; then
        required="$(cat "$STATE/pgdata/PG_VERSION")"
    fi
    local -a candidates=()
    if [[ -n "$PG_BIN_OVERRIDE" ]]; then
        candidates+=("$PG_BIN_OVERRIDE")
    elif [[ -n "$required" ]]; then
        candidates+=("/usr/lib/postgresql/$required/bin")
        if command -v pg_config >/dev/null 2>&1; then
            candidates+=("$(pg_config --bindir)")
        fi
    else
        while IFS= read -r candidate; do
            [[ -n "$candidate" ]] && candidates+=("$candidate")
        done < <(printf '%s\n' /usr/lib/postgresql/*/bin | sort -Vr)
        if command -v pg_config >/dev/null 2>&1; then
            candidates+=("$(pg_config --bindir)")
        fi
    fi
    for candidate in "${candidates[@]}"; do
        [[ -x "$candidate/initdb" && -x "$candidate/pg_ctl" && -x "$candidate/postgres" && -x "$candidate/psql" && -x "$candidate/createdb" ]] || continue
        version="$("$candidate/postgres" --version)"
        version="${version##* }"
        major="${version%%.*}"
        [[ "$major" =~ ^[0-9]+$ && "$major" -ge 14 ]] || continue
        [[ -z "$required" || "$major" == "$required" ]] || continue
        PG_BIN="$candidate"
        return 0
    done
    return 1
}

install_dependencies() {
    if ! find_pg || ! command -v cc >/dev/null 2>&1 || ! command -v curl >/dev/null 2>&1; then
        command -v apt-get >/dev/null 2>&1 || die "install PostgreSQL 14+, build tools and curl, or use Ubuntu/Debian"
        command -v sudo >/dev/null 2>&1 || die "sudo is required to install missing OS packages"
        log "Installing missing OS dependencies via apt"
        sudo apt-get update
        sudo apt-get install -y --no-install-recommends build-essential curl ca-certificates postgresql postgresql-client
    fi
    find_pg || die "PostgreSQL 14+ server binaries not found or existing cluster major unavailable; set PG_BIN"
    if ! command -v rustup >/dev/null 2>&1; then
        log "Installing rustup for $DB_USER"
        local installer
        installer="$(mktemp)"
        if ! curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "$installer" ||
            ! sh "$installer" -y --profile minimal --default-toolchain none; then
            rm -f -- "$installer"
            die "rustup installation failed"
        fi
        rm -f -- "$installer"
    fi
    log "Preparing stable Rust toolchain"
    rustup toolchain install stable --profile minimal --component clippy --component rustfmt
}

prepare_paths() {
    if [[ "$ACTION" == setup ]]; then
        mkdir -p -m 700 -- "$STATE"
    else
        [[ -d "$STATE" ]] || die "native stack is not initialized; run setup first"
    fi
    STATE="$(cd -- "$STATE" && pwd -P)"
    [[ -O "$STATE" ]] || die "state directory must be owned by $DB_USER"
    [[ "$(stat -c '%a' "$STATE")" == 700 ]] || die "state directory must have mode 700; choose a dedicated directory"
    # PostgreSQL configuration literal and Linux Unix-socket path limits.
    [[ "$STATE" != *"'"* && "$STATE" != *\\* && "$STATE" != *$'\n'* ]] || die "state path cannot contain quotes, backslashes or newlines"
    DATA="$STATE/pgdata"
    SOCKET="$STATE/socket"
    LOG="$STATE/postgres.log"
    [[ "$(printf '%s' "$SOCKET/.s.PGSQL.$PORT" | wc -c)" -le 107 ]] || die "Unix socket path too long; set TITAN_NATIVE_DIR to a shorter private path"
    mkdir -p -m 700 -- "$SOCKET"
    [[ ! -L "$DATA" && ! -L "$SOCKET" ]] || die "cluster and socket paths cannot be symlinks"
    [[ -O "$SOCKET" && "$(stat -c '%a' "$SOCKET")" == 700 ]] || die "socket directory must be private and user-owned"
}

initialize_cluster() {
    if [[ ! -f "$DATA/PG_VERSION" ]]; then
        [[ ! -e "$DATA" ]] || die "incomplete cluster at $DATA; inspect it before retrying"
        log "Initializing private PostgreSQL cluster"
        "$PG_BIN/initdb" -D "$DATA" --username="$DB_USER" --auth-local=peer --auth-host=scram-sha-256 --encoding=UTF8 --locale=C
        cat >> "$DATA/postgresql.conf" <<CONF

# Titan native development cluster: Unix socket only.
listen_addresses = ''
port = $PORT
unix_socket_directories = '$SOCKET'
unix_socket_permissions = 0700
CONF
    fi
}

start_cluster() {
    [[ -f "$DATA/PG_VERSION" ]] || die "run setup first"
    if "$PG_BIN/pg_ctl" -D "$DATA" status >/dev/null 2>&1; then
        log "Native PostgreSQL is already running"
    else
        log "Starting native PostgreSQL"
        "$PG_BIN/pg_ctl" -D "$DATA" -l "$LOG" -w start
    fi
    # Connect to the private socket explicitly, never a system PostgreSQL instance.
    PSQL=("$PG_BIN/psql" -X -v ON_ERROR_STOP=1 -h "$SOCKET" -p "$PORT" -U "$DB_USER")
    "${PSQL[@]}" -d postgres -Atc 'SELECT 1' >/dev/null
}

require_running() {
    [[ -f "$DATA/PG_VERSION" ]] || die "run setup first"
    "$PG_BIN/pg_ctl" -D "$DATA" status >/dev/null 2>&1 || die "native PostgreSQL is stopped; run start"
    PSQL=("$PG_BIN/psql" -X -v ON_ERROR_STOP=1 -h "$SOCKET" -p "$PORT" -U "$DB_USER")
}

create_database() {
    if [[ "$("${PSQL[@]}" -d postgres -Atc "SELECT 1 FROM pg_database WHERE datname = 'titan'")" != 1 ]]; then
        log "Creating titan database"
        "$PG_BIN/createdb" -h "$SOCKET" -p "$PORT" -U "$DB_USER" titan
    fi
}

apply_migrations() {
    local migration name checksum
    local -a migrations=()
    shopt -s nullglob
    migrations=("$ROOT"/storage/migrations/*.sql)
    shopt -u nullglob
    (( ${#migrations[@]} > 0 )) || die "no SQL migrations found"
    for migration in "${migrations[@]}"; do
        name="$(basename -- "$migration")"
        checksum="$(sha256sum -- "$migration")"
        checksum="${checksum%% *}"
        # The Docker entrypoint uses standalone BEGIN/COMMIT files.
        # Strip only the outer transaction for the native atomic migration ledger.
        [[ "$(head -n 1 "$migration")" == 'BEGIN;' && "$(tail -n 1 "$migration")" == 'COMMIT;' ]] ||
            die "$name must start with BEGIN; and end with COMMIT;"
        log "Checking migration $name"
        {
            cat <<'SQL'
SELECT pg_advisory_xact_lock(749210001);
CREATE SCHEMA IF NOT EXISTS titan_meta;
CREATE TABLE IF NOT EXISTS titan_meta.schema_migrations (
    name text PRIMARY KEY,
    sha256 text NOT NULL,
    applied_at timestamptz NOT NULL DEFAULT now()
);
SELECT EXISTS (SELECT 1 FROM titan_meta.schema_migrations WHERE name = :'migration') AS applied,
       NOT EXISTS (SELECT 1 FROM titan_meta.schema_migrations WHERE name = :'migration' AND sha256 <> :'checksum') AS checksum_ok
\gset
\if :checksum_ok
\else
DO $$ BEGIN RAISE EXCEPTION 'Applied migration checksum mismatch'; END $$;
\endif
\if :applied
\echo Migration already applied
\else
SQL
            sed '1d;$d' "$migration"
            cat <<'SQL'
INSERT INTO titan_meta.schema_migrations (name, sha256) VALUES (:'migration', :'checksum');
\endif
SQL
        } | "${PSQL[@]}" -d titan --single-transaction -v migration="$name" -v checksum="$checksum" -f -
    done
}

run_tests() {
    log "Running PostgreSQL smoke tests (transaction rolled back)"
    "${PSQL[@]}" -d titan -f "$ROOT/storage/tests/smoke.sql"
    log "Building and testing Rust workspace"
    command -v rustup >/dev/null 2>&1 || die "rustup not found; run setup first"
    # Invoke Cargo via rustup explicitly even if distro Cargo shadows its proxy.
    (
        cd "$ROOT"
        rustup run stable cargo --version &&
        rustup run stable cargo build --workspace --all-targets &&
        rustup run stable cargo test --workspace --all-targets &&
        rustup run stable cargo clippy --workspace --all-targets -- -D warnings
    )
}

prepare_paths
if [[ "$ACTION" == setup ]]; then
    install_dependencies
else
    find_pg || die "matching PostgreSQL server binaries unavailable; set PG_BIN"
fi

case "$ACTION" in
    setup)
        initialize_cluster
        start_cluster
        create_database
        apply_migrations
        run_tests
        log "Native Titan development stack is ready"
        printf 'Database: titan\nRole: %s (local development cluster owner)\nUnix socket: %s\nPort: %s\nData: %s\n' "$DB_USER" "$SOCKET" "$PORT" "$DATA"
        printf 'Connect: scripts/setup-native.sh psql\nStop: scripts/setup-native.sh stop\n'
        ;;
    start) start_cluster ;;
    stop)
        if "$PG_BIN/pg_ctl" -D "$DATA" status >/dev/null 2>&1; then
            "$PG_BIN/pg_ctl" -D "$DATA" -m fast -w stop
        else
            log "Native PostgreSQL is already stopped"
        fi
        ;;
    status) "$PG_BIN/pg_ctl" -D "$DATA" status ;;
    test) require_running; run_tests ;;
    psql) require_running; exec "${PSQL[@]}" -d titan ;;
esac
