-- Subscription state is authoritative for access/entitlements.
-- Authenticated clients may read their organization's subscription, but must not
-- self-assign a plan or alter status/dates/metadata. Trusted server-side code
-- using the service_role key bypasses RLS and remains responsible for writes.
--
-- Some deployments do not include the optional subscription table. Keep a clean
-- migration replay possible while preserving the policy lockdown wherever it exists.
do $$
begin
  if to_regclass('public.organization_subscriptions') is not null then
    execute 'drop policy if exists organization_subscriptions_insert on public.organization_subscriptions';
    execute 'drop policy if exists organization_subscriptions_update on public.organization_subscriptions';
    execute 'drop policy if exists organization_subscriptions_delete on public.organization_subscriptions';
  end if;
end
$$;
