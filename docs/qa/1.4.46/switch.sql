-- XEPDB1 disposable only, after fixture.sql. VOAD_QA owns the lab queue and job.
whenever sqlerror exit failure
alter session set container=XEPDB1;
create user VOAD_RECEIVER no authentication;
alter session set current_schema=VOAD_QA;
create type VOAD_BASE2 as object (n number, member function get_n return number) not final;
/
create type body VOAD_BASE2 as member function get_n return number is begin return self.n; end; end;
/
begin
 dbms_scheduler.create_job(job_name=>'VOAD_QA.VOAD_JOB_SWITCH',job_type=>'PLSQL_BLOCK',job_action=>'BEGIN NULL; END;',start_date=>systimestamp+interval '1' day,enabled=>false,auto_drop=>false);
 dbms_aqadm.create_queue_table(queue_table=>'VOAD_QA.VOAD_TEST_QT',queue_payload_type=>'RAW');
 dbms_aqadm.create_queue(queue_name=>'VOAD_QA.VOAD_TEST_QUEUE',queue_table=>'VOAD_QA.VOAD_TEST_QT');
end;
/
exit
