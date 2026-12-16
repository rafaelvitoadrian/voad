whenever sqlerror exit failure
alter session set container=XEPDB1;
grant create job to VOAD_QA;
begin
 dbms_scheduler.create_program(program_name=>'VOAD_QA.VOAD_SB_PROGRAM',program_type=>'STORED_PROCEDURE',program_action=>'VOAD_QA.VOAD_NO_EXECUTION',number_of_arguments=>1,enabled=>false);
 dbms_scheduler.define_program_argument('VOAD_QA.VOAD_SB_PROGRAM',1,'P_INPUT','VARCHAR2','fixture');
 dbms_scheduler.create_job(job_name=>'VOAD_QA.VOAD_SB_JOB',program_name=>'VOAD_QA.VOAD_SB_PROGRAM',enabled=>false,auto_drop=>false);
end;
/
grant execute on VOAD_QA.VOAD_SB_PROGRAM to VOAD_LIMITED;
select owner,table_name,type,grantee from dba_tab_privs where table_name='VOAD_SB_PROGRAM';
exit
