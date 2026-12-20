-- Disposable XEPDB1 only. Run after 1.4.45/fixture.sql and 1.4.33/user.sql.
-- The user and role tests require VOAD_ONE, VOAD_CHILD and VOAD_AUX.
whenever sqlerror exit failure
alter session set container=XEPDB1;
grant alter database, alter tablespace to VOAD_QA;
grant update (id) on VOAD_QA.VOAD_RELEASE_TEST to VOAD_LIMITED;
begin
  dbms_scheduler.create_program(program_name=>'VOAD_QA.VOAD_SINGLE',program_type=>'PLSQL_BLOCK',program_action=>'BEGIN NULL; END;',enabled=>false);
end;
/
exit
