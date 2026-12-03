-- Keep published QR snapshots consistent with their live product and lot source data.
-- Public-facing source fields may be corrected only after the related passport is revoked.
create or replace function public.prevent_published_passport_source_mutation()
returns trigger
language plpgsql
set search_path to ''
as $function$
declare
  v_has_published_passport boolean := false;
begin
  if tg_table_name = 'lots' then
    if old.product_id is not distinct from new.product_id
       and old.lot_code is not distinct from new.lot_code
       and old.manufactured_on is not distinct from new.manufactured_on
       and old.expires_on is not distinct from new.expires_on
       and old.source_organization_id is not distinct from new.source_organization_id
       and old.source_batch_id is not distinct from new.source_batch_id
       and old.publish_source_traceability is not distinct from new.publish_source_traceability then
      return new;
    end if;
    select exists (
      select 1 from public.passports p
      where p.lot_id = old.id and p.status = 'published'
    ) into v_has_published_passport;
  elsif tg_table_name = 'products' then
    if old.category_id is not distinct from new.category_id
       and old.code is not distinct from new.code
       and old.name_fr is not distinct from new.name_fr
       and old.public_description_fr is not distinct from new.public_description_fr
       and old.public_usage_fr is not distinct from new.public_usage_fr then
      return new;
    end if;
    select exists (
      select 1
      from public.lots l
      join public.passports p on p.lot_id = l.id
      where l.product_id = old.id and p.status = 'published'
    ) into v_has_published_passport;
  elsif tg_table_name = 'product_categories' then
    if old.name_fr is not distinct from new.name_fr then
      return new;
    end if;
    select exists (
      select 1
      from public.products pr
      join public.lots l on l.product_id = pr.id
      join public.passports p on p.lot_id = l.id
      where pr.category_id = old.id and p.status = 'published'
    ) into v_has_published_passport;
  end if;

  if v_has_published_passport then
    raise exception 'published_passport_source_immutable'
      using errcode = '23514',
            detail = 'Revoke the published passport before changing data represented by its QR snapshot.';
  end if;
  return new;
end;
$function$;

drop trigger if exists lots_published_passport_source_guard on public.lots;
create trigger lots_published_passport_source_guard
before update of product_id, lot_code, manufactured_on, expires_on,
  source_organization_id, source_batch_id, publish_source_traceability
on public.lots
for each row execute function public.prevent_published_passport_source_mutation();

drop trigger if exists products_published_passport_source_guard on public.products;
create trigger products_published_passport_source_guard
before update of category_id, code, name_fr, public_description_fr, public_usage_fr
on public.products
for each row execute function public.prevent_published_passport_source_mutation();

drop trigger if exists product_categories_published_passport_source_guard on public.product_categories;
create trigger product_categories_published_passport_source_guard
before update of name_fr
on public.product_categories
for each row execute function public.prevent_published_passport_source_mutation();
