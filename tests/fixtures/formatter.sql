-- case: column order
select sku,bin_no,units from inventory order by bin_no,sku;
-- case: routine
create or replace procedure count_bins(p_zone in number,p_size out number) is begin select count(*) into p_size from bins where zone_id=p_zone; end;
-- case: grouping
select (units+reserved)*(price-discount) as gross from crate;
-- case: multiline
select 'two
lines' from dual;
-- case: tabs
select	1	as	total	from dual;
-- case: boolean
select * from books where (pages>30 and price<9) or binding is null;
-- case: update
update parcels set shipped_at=sysdate where parcel_id=:id;
-- case: arithmetic
select 5+3*units-2 from stock;
-- case: binds
select :a,:b,:a from dual;
-- case: declaration
declare v_count number := 4; begin null; end;
-- case: assignment
begin :total := :base + 4; end;
-- case: parameters
begin reserve_item(p_sku => :key, p_limit => 3); end;
-- case: nested
select case when qty=0 then 'closed' else 'open' end as label from orders;
-- case: block
begin if :ready=1 then begin null; end; end if; end;
-- case: quoted identifier
select "key","value" from report_data;
-- case: comments
select /* pending */ code from queue_items where age>2; -- retry later
-- case: window
select sum(cost) over(partition by region order by shipped_at) from shipments;
-- case: membership
select code from catalog where group_id in (11,12,13) order by code;
