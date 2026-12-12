-- 1) Clave que firma las skins, guardada cifrada en Vault. La crea la función `yggdrasil` la primera
--    vez: nadie la escribe ni la ve.
create or replace function public.skins_firma_leer()
returns text language sql stable security definer set search_path = '' as $$
  select decrypted_secret from vault.decrypted_secrets where name = 'skins_firma';
$$;

-- Guarda la clave solo si no hay ninguna y devuelve la que vale. Con dos peticiones a la vez, las
-- dos acaban usando la misma.
create or replace function public.skins_firma_crear(p_clave text)
returns text language plpgsql security definer set search_path = '' as $$
declare
  actual text;
begin
  perform pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtext('skins_firma'));
  select decrypted_secret into actual from vault.decrypted_secrets where name = 'skins_firma';
  if actual is not null then
    return actual;
  end if;
  perform vault.create_secret(p_clave, 'skins_firma', 'Firma de skins y capas (yggdrasil)');
  return p_clave;
end;
$$;

-- 2) Pase de juego: 24 horas y solo para entrar a mundos. Se guarda su hash, nunca el pase.
create table if not exists public.juego_pases (
  hash text primary key check (hash ~ '^[0-9a-f]{64}$'),
  user_id uuid not null references auth.users (id) on delete cascade,
  expires_at timestamptz not null default now() + interval '24 hours'
);
create index if not exists juego_pases_user_idx on public.juego_pases (user_id, expires_at desc);
alter table public.juego_pases enable row level security;
revoke all on public.juego_pases from public, anon, authenticated;

-- Guarda el pase. Borra los caducados y deja los 5 últimos de cada jugador.
create or replace function public.juego_pase_crear(p_user uuid, p_hash text)
returns void language plpgsql security definer set search_path = '' as $$
begin
  delete from public.juego_pases where expires_at <= now();
  insert into public.juego_pases (hash, user_id) values (p_hash, p_user);
  delete from public.juego_pases p
   where p.user_id = p_user
     and p.hash not in (
       select q.hash from public.juego_pases q
        where q.user_id = p_user
        order by q.expires_at desc, (q.hash = p_hash) desc
        limit 5
     );
end;
$$;

create or replace function public.juego_pase_usuario(p_hash text)
returns uuid language sql stable security definer set search_path = '' as $$
  select user_id from public.juego_pases where hash = p_hash and expires_at > now();
$$;

revoke all on function public.skins_firma_leer() from public, anon, authenticated;
revoke all on function public.skins_firma_crear(text) from public, anon, authenticated;
revoke all on function public.juego_pase_crear(uuid, text) from public, anon, authenticated;
revoke all on function public.juego_pase_usuario(text) from public, anon, authenticated;
grant execute on function public.skins_firma_leer() to service_role;
grant execute on function public.skins_firma_crear(text) to service_role;
grant execute on function public.juego_pase_crear(uuid, text) to service_role;
grant execute on function public.juego_pase_usuario(text) to service_role;
