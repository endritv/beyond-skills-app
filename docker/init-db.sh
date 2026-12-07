#!/bin/sh
set -eu
export APP_DB_PASSWORD="$(cat /run/secrets/postgres_password)"
psql --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" --set ON_ERROR_STOP=1 <<'SQL'
\getenv app_password APP_DB_PASSWORD
CREATE ROLE switchyard LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE PASSWORD :'app_password';
ALTER DATABASE switchyard OWNER TO switchyard;
ALTER ROLE postgres PASSWORD NULL;
SQL
