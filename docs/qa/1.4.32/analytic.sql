whenever sqlerror exit failure
alter session set container=XEPDB1;
alter session set current_schema=VOAD_QA;
create table VOAD_SALES (city_id number, amount number);
insert into VOAD_SALES values (10, 30);
insert into VOAD_SALES values (20, 60);
commit;
create analytic view VOAD_SALES_AV
 using VOAD_SALES
 dimension by (VOAD_GEO_DIM key city_id references city_id hierarchies (VOAD_GEO_HIER default))
 measures (sales fact amount);
grant select on VOAD_SALES_AV to VOAD_LIMITED;
exit
