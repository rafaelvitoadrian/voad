whenever sqlerror exit failure
alter session set container=XEPDB1;
create table VOAD_QA.VOAD_GEO (city_id number primary key, region_id number not null);
insert into VOAD_QA.VOAD_GEO values (10, 1);
insert into VOAD_QA.VOAD_GEO values (20, 1);
commit;
alter session set current_schema=VOAD_QA;
create attribute dimension VOAD_GEO_DIM
 using VOAD_GEO
 attributes (city_id, region_id)
 level city key city_id determines (region_id)
 level region key region_id;
create hierarchy VOAD_GEO_HIER using VOAD_GEO_DIM (city child of region);
grant select on VOAD_GEO_HIER to VOAD_LIMITED;
create view VOAD_QA.VOAD_GEO_VIEW as select city_id from VOAD_QA.VOAD_GEO_HIER;
begin
 dbms_rule_adm.create_rule('VOAD_QA.VOAD_SB_RULE', '1 = 1');
end;
/
begin
 dbms_xmlschema.registerSchema(schemaURL=>'https://example.invalid/VOAD_QA.xsd',
 schemaDoc=>'<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema"><xs:element name="VOAD_TEXT" type="xs:string"/></xs:schema>',
 local=>true, genTypes=>false, genTables=>false,owner=>'VOAD_QA');
end;
/
exit
