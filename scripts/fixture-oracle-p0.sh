#!/usr/bin/env bash
# Dedicated ephemeral runner. No existing database or external credentials.
set -euo pipefail
export VOAD_TEST_ORACLE_HOST=127.0.0.1 VOAD_TEST_ORACLE_SERVICE=XEPDB1
export VOAD_TEST_ORACLE_USER=VOAD_QA VOAD_TEST_LIMITED_USER=VOAD_LIMITED
export VOAD_DISPOSABLE_XE=yes
export ORACLE_PASSWORD VOAD_TEST_ORACLE_PASSWORD VOAD_TEST_LIMITED_PASSWORD
ORACLE_PASSWORD=Qa$(openssl rand -hex 12)
VOAD_TEST_ORACLE_PASSWORD=Qa$(openssl rand -hex 12)
VOAD_TEST_LIMITED_PASSWORD=Qa$(openssl rand -hex 12)
if [[ ${GITHUB_ACTIONS:-} == true ]]; then
  printf '::add-mask::%s\n' "$ORACLE_PASSWORD" "$VOAD_TEST_ORACLE_PASSWORD" "$VOAD_TEST_LIMITED_PASSWORD"
fi
container=$(docker run -d --rm -p 127.0.0.1::1521 -e ORACLE_PASSWORD gvenzl/oracle-xe:21-slim-faststart)
trap 'docker stop -t 10 "$container" >/dev/null' EXIT
unset ORACLE_PASSWORD
export VOAD_TEST_ORACLE_PORT
VOAD_TEST_ORACLE_PORT=$(docker port "$container" 1521/tcp | cut -d: -f2)
for attempt in {1..90}; do
  if docker exec "$container" healthcheck.sh >/dev/null 2>&1; then break; fi
  sleep 3
done
docker exec "$container" healthcheck.sh
docker exec -i "$container" sqlplus -s / as sysdba <<SQL
whenever sqlerror exit failure rollback
alter session set container=XEPDB1;
create user VOAD_QA identified by "$VOAD_TEST_ORACLE_PASSWORD" quota 64M on users;
grant create session, create table to VOAD_QA;
grant select on sys.v_\$session to VOAD_QA;
grant select on sys.v_\$mystat to VOAD_QA;
grant select on sys.v_\$statname to VOAD_QA;
create user VOAD_LIMITED identified by "$VOAD_TEST_LIMITED_PASSWORD";
grant create session to VOAD_LIMITED;
create table VOAD_QA.VOAD_RELEASE_TEST (id number, seq number, name varchar2(100), details clob, primary key(id,seq));
insert into VOAD_QA.VOAD_RELEASE_TEST values(1,1,'fixture',rpad('v',2000,'v'));
commit;
select banner from v\$version;
exit
SQL
bash scripts/test-oracle-p0.sh
