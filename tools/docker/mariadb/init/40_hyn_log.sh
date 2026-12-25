#!/usr/bin/env bash
# Creates the log database `hyn_log` and lets the account of the services add rows to it.
#
# A new data volume runs this by itself (the MariaDB image runs everything in /docker-entrypoint-initdb.d once). For a
# volume that already exists, start it by hand, from src/:
#
#   docker compose exec mariadb bash /docker-entrypoint-initdb.d/40_hyn_log.sh
#
# It only adds: an existing database, table or row stays as it is, so it may run any number of times. The tables are
# those of src/db/scripts/mariadb/log, mounted at /hyn_log. The users of that folder (`hyn_*`, `900_grants.sql`) belong
# to the new server and are left out: this stack has the one account of MARIADB_USER.
#
# The image sources files that are not executable, so everything happens in a subshell.
(
    set -euo pipefail
    shopt -s nullglob
    scripts=(/hyn_log/0*.sql)
    if ((${#scripts[@]} == 0)); then
        echo "hyn_log: no scripts at /hyn_log, the log database is not created" >&2
        exit 0
    fi
    run() { MYSQL_PWD="$MARIADB_ROOT_PASSWORD" mariadb --protocol=socket -uroot --batch; }
    for script in "${scripts[@]}"; do
        run <"$script"
    done
    run <<<"GRANT SELECT, INSERT ON hyn_log.* TO '${MARIADB_USER}'@'%';"
    echo "hyn_log: ready"
)
