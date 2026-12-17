whenever sqlerror exit failure
alter session set container=XEPDB1;
create user VOAD_EMPTY no authentication;
create role VOAD_READER;
grant create view to VOAD_READER;
grant VOAD_READER to VOAD_LIMITED;
grant select on VOAD_QA.VOAD_RELEASE_TEST to VOAD_LIMITED;
exit
