-- Disposable XEPDB1 only. Install after switch.sql and analytic.sql.
whenever sqlerror exit failure
alter session set container=XEPDB1;
create user VOAD_CHILD_OWNER no authentication;
grant select on VOAD_ONE.OTHER_CHILD to VOAD_QA;
create role VOAD_GRANTEE;
grant VOAD_GRANTEE to VOAD_QA with admin option;
grant create synonym to VOAD_QA with admin option;
create directory VOAD_TEST_DIR as '/tmp/voad-qa46-empty';
grant read,write,execute on directory VOAD_TEST_DIR to VOAD_QA with grant option;
create edition VOAD_TEST_ED;
grant use on edition VOAD_TEST_ED to VOAD_QA with grant option;
begin
 dbms_scheduler.create_job_class(job_class_name=>'VOAD_TEST_CLASS');
end;
/
grant execute on SYS.VOAD_TEST_CLASS to VOAD_QA with grant option;
alter session set current_schema=VOAD_QA;
create type VOAD_BASE as object (n number) not final;
/
create function VOAD_FUN return number is begin return 1;end;
/
create procedure VOAD_PROC is begin null;end;
/
create library VOAD_LIBRARY as '/tmp/voad-qa46-empty/absent.so';
/
begin
 dbms_scheduler.create_schedule(schedule_name=>'VOAD_QA.VOAD_SCHEDULE',repeat_interval=>'FREQ=DAILY');
end;
/
create table VOAD_PARENT_UNIQUE (n number unique);
create table VOAD_CHILD_UNIQUE (x number, constraint VOAD_FK_UNIQUE foreign key (x) references VOAD_PARENT_UNIQUE(n));
begin
 for i in 1..40 loop
  execute immediate 'alter table VOAD_CHILD_UNIQUE add constraint VOAD_MULTI_'||i||' check (x <> '||i||')';
 end loop;
end;
/
exit
