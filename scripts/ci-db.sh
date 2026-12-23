#!/usr/bin/env bash
# Asks the Postgres and the MySQL of the runner, and a MariaDB from Docker, with the tests of wisply-db.
set -euo pipefail

sql=crates/wisply-db/tests/servers.sql

sudo systemctl start postgresql mysql
sudo -u postgres psql -v ON_ERROR_STOP=1 -c "create role app login password 'secret'"
sudo -u postgres createdb -O app shop
PGPASSWORD=secret psql -h 127.0.0.1 -U app -d shop -v ON_ERROR_STOP=1 -c "create sequence counter" -f "$sql"

mysql -h 127.0.0.1 -uroot -proot <<'SQL'
create database shop character set utf8mb4;
create user app@'%' identified with caching_sha2_password by 'secret';
create user old@'%' identified with mysql_native_password by 'secret';
grant all on shop.* to app@'%';
grant all on shop.* to old@'%';
SQL
mysql -h 127.0.0.1 -uapp -psecret --default-character-set=utf8mb4 shop < "$sql"

docker run -d --name maria -p 3307:3306 -e MARIADB_ROOT_PASSWORD=root -e MARIADB_DATABASE=shop -e MARIADB_USER=app \
  -e MARIADB_PASSWORD=secret mariadb:11
maria() { docker exec -i maria mariadb -h 127.0.0.1 -uapp -psecret --default-character-set=utf8mb4 shop "$@"; }
for _ in $(seq 60); do maria -e "select 1" > /dev/null 2>&1 && break; sleep 1; done
maria < "$sql"

export WISPLY_DB_POSTGRES=postgres://app:secret@127.0.0.1:5432/shop
export WISPLY_DB_MYSQL=mysql://app:secret@127.0.0.1:3306/shop
export WISPLY_DB_MYSQL_NATIVE=mysql://old:secret@127.0.0.1:3306/shop
export WISPLY_DB_MARIADB=mariadb://app:secret@127.0.0.1:3307/shop
cargo nextest run -p wisply-db --test servers --run-ignored only --locked --no-fail-fast
