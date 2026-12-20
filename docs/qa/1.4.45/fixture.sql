-- SQL*Plus. Use an empty disposable VOAD_QA schema only, after the basic fixture.
-- The implementation type advertises the ODCI interface for CREATE INDEXTYPE.
-- It intentionally cannot build or scan an index.
whenever sqlerror exit failure
begin
 if user <> 'VOAD_QA' then raise_application_error(-20002,'Requires disposable VOAD_QA'); end if;
end;
/
create type T45_A as object (id number);
/
create type T45_B as object (id number);
/
create function V45_FUN(x number) return number deterministic is begin return x;end;
/
create type V45_IMPL as object (
 marker number,
 static function ODCIGetInterfaces(ifclist out sys.ODCIObjectList) return number,
 static function ODCIIndexCreate(ia sys.ODCIIndexInfo, parms varchar2, env sys.ODCIEnv) return number,
 static function ODCIIndexAlter(ia sys.ODCIIndexInfo, parms in out varchar2, opt number, env sys.ODCIEnv) return number,
 static function ODCIIndexDrop(ia sys.ODCIIndexInfo,env sys.ODCIEnv) return number,
 static function ODCIIndexStart(sctx in out V45_IMPL, ia sys.ODCIIndexInfo, op sys.ODCIPredInfo, qi sys.ODCIQueryInfo, strt number, stop number, env sys.ODCIEnv) return number,
 member function ODCIIndexFetch(nrows number,rids out sys.ODCIRidList,env sys.ODCIEnv) return number,
 member function ODCIIndexClose(env sys.ODCIEnv) return number
);
/
show errors

create type body V45_IMPL as
 static function ODCIGetInterfaces(ifclist out sys.ODCIObjectList) return number is begin ifclist:=sys.ODCIObjectList(sys.ODCIObject('SYS','ODCIINDEX2')); return 0; end;
 static function ODCIIndexCreate(ia sys.ODCIIndexInfo, parms varchar2, env sys.ODCIEnv) return number is begin return 1; end;
 static function ODCIIndexAlter(ia sys.ODCIIndexInfo, parms in out varchar2, opt number, env sys.ODCIEnv) return number is begin return 1; end;
 static function ODCIIndexDrop(ia sys.ODCIIndexInfo,env sys.ODCIEnv) return number is begin return 1; end;
 static function ODCIIndexStart(sctx in out V45_IMPL, ia sys.ODCIIndexInfo, op sys.ODCIPredInfo, qi sys.ODCIQueryInfo, strt number, stop number, env sys.ODCIEnv) return number is begin return 1; end;
 member function ODCIIndexFetch(nrows number,rids out sys.ODCIRidList,env sys.ODCIEnv) return number is begin return 1; end;
 member function ODCIIndexClose(env sys.ODCIEnv) return number is begin return 1; end;
end;
/
show errors
