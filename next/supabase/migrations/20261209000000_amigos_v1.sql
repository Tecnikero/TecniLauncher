-- Amigos v1 de KeroLauncher Next (docs/architecture/kero-next-foundation.md §9 y §10).
--
-- Identidades: cuenta TecniStudio (auth.users + perfiles.username) o cuenta Microsoft (UUID de
-- Minecraft verificado con Mojang por la Edge Function `social`; el cliente nunca manda el UUID).
--
-- Solo crea objetos NUEVOS (prefijo `social_` y `amigos_`). No toca perfiles, skins, capas,
-- perfiles_compartidos ni yggdrasil.
--
-- Acceso: las tablas tienen RLS activada y NINGUNA política, y las funciones solo se pueden
-- ejecutar con service_role. Es decir: nadie con la clave anon ni con sesión puede leer ni
-- escribir nada directamente; todo pasa por la Edge Function `social`, que autentica y llama a
-- estas funciones con el id del usuario ya verificado (`p_me`).

-- ---------------------------------------------------------------------------------------------
-- Tablas
-- ---------------------------------------------------------------------------------------------

create table public.social_users (
  id                uuid primary key default gen_random_uuid(),
  kind              text not null check (kind in ('tecnistudio', 'microsoft')),
  tecni_user        uuid unique references auth.users (id) on delete cascade,
  mc_uuid           uuid unique,
  name              text not null check (name ~ '^[A-Za-z0-9_]{1,16}$'),
  allow_requests    text not null default 'everyone' check (allow_requests in ('everyone', 'nobody')),
  presence_visible  text not null default 'friends'  check (presence_visible in ('friends', 'nobody')),
  last_seen_visible text not null default 'friends'  check (last_seen_visible in ('friends', 'nobody')),
  online            boolean not null default false,
  last_seen_at      timestamptz,
  created_at        timestamptz not null default now(),
  check ((kind = 'tecnistudio' and tecni_user is not null and mc_uuid is null)
      or (kind = 'microsoft'   and mc_uuid is not null and tecni_user is null))
);
create index social_users_name_idx on public.social_users (lower(name));

create table public.social_requests (
  id          uuid primary key default gen_random_uuid(),
  sender_id   uuid not null references public.social_users (id) on delete cascade,
  receiver_id uuid not null references public.social_users (id) on delete cascade,
  created_at  timestamptz not null default now(),
  unique (sender_id, receiver_id),
  check (sender_id <> receiver_id)
);
create index social_requests_receiver_idx on public.social_requests (receiver_id);

create table public.social_friendships (
  user_a     uuid not null references public.social_users (id) on delete cascade,
  user_b     uuid not null references public.social_users (id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (user_a, user_b),
  check (user_a < user_b)
);
create index social_friendships_b_idx on public.social_friendships (user_b);

create table public.social_blocks (
  blocker_id uuid not null references public.social_users (id) on delete cascade,
  blocked_id uuid not null references public.social_users (id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (blocker_id, blocked_id),
  check (blocker_id <> blocked_id)
);
create index social_blocks_blocked_idx on public.social_blocks (blocked_id);

-- Caché de tokens de Minecraft ya verificados con Mojang (solo el sha256, nunca el token).
create table public.social_mc_tokens (
  token_sha256 text primary key,
  user_id      uuid not null references public.social_users (id) on delete cascade,
  expires_at   timestamptz not null
);

-- Envíos por día, para el límite (no guarda a quién).
create table public.social_send_log (
  user_id uuid not null references public.social_users (id) on delete cascade,
  sent_at timestamptz not null default now()
);
create index social_send_log_idx on public.social_send_log (user_id, sent_at);

alter table public.social_users      enable row level security;
alter table public.social_requests   enable row level security;
alter table public.social_friendships enable row level security;
alter table public.social_blocks     enable row level security;
alter table public.social_mc_tokens  enable row level security;
alter table public.social_send_log   enable row level security;

revoke all on public.social_users, public.social_requests, public.social_friendships,
  public.social_blocks, public.social_mc_tokens, public.social_send_log
  from anon, authenticated;

-- ---------------------------------------------------------------------------------------------
-- Funciones (solo service_role). Todas reciben `p_me`, el usuario ya verificado.
-- Errores: se lanzan con un código corto en el mensaje (`amigos:...`) que la app traduce.
-- ---------------------------------------------------------------------------------------------

-- Crea o actualiza la identidad social. Para TecniStudio, el nombre sale de perfiles.username.
create function public.amigos_identity_tecni(p_user uuid)
returns uuid language plpgsql security definer set search_path = '' as $$
declare v_name text; v_id uuid;
begin
  select username into v_name from public.perfiles where id = p_user;
  if v_name is null then raise exception 'amigos:no_profile'; end if;
  insert into public.social_users (kind, tecni_user, name)
  values ('tecnistudio', p_user, v_name)
  on conflict (tecni_user) do update set name = excluded.name
  returning id into v_id;
  return v_id;
end $$;

create function public.amigos_identity_mc(p_uuid uuid, p_name text, p_token_sha256 text)
returns uuid language plpgsql security definer set search_path = '' as $$
declare v_id uuid;
begin
  insert into public.social_users (kind, mc_uuid, name)
  values ('microsoft', p_uuid, p_name)
  on conflict (mc_uuid) do update set name = excluded.name
  returning id into v_id;
  delete from public.social_mc_tokens where expires_at < now();
  insert into public.social_mc_tokens (token_sha256, user_id, expires_at)
  values (p_token_sha256, v_id, now() + interval '1 hour')
  on conflict (token_sha256) do update set user_id = excluded.user_id, expires_at = excluded.expires_at;
  return v_id;
end $$;

create function public.amigos_mc_cached(p_token_sha256 text)
returns uuid language sql security definer set search_path = '' as $$
  select user_id from public.social_mc_tokens
  where token_sha256 = p_token_sha256 and expires_at > now();
$$;

create function public.amigos_blocked_between(a uuid, b uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.social_blocks
                 where (blocker_id = a and blocked_id = b) or (blocker_id = b and blocked_id = a));
$$;

create function public.amigos_are_friends(a uuid, b uuid)
returns boolean language sql stable security definer set search_path = '' as $$
  select exists (select 1 from public.social_friendships
                 where user_a = least(a, b) and user_b = greatest(a, b));
$$;

-- Búsqueda por nombre EXACTO (sin mayúsculas). Puede haber uno de cada tipo. No revela bloqueos
-- ni privacidad, y no devuelve al propio usuario.
create function public.amigos_find(p_me uuid, p_name text)
returns table (id uuid, name text, kind text)
language sql stable security definer set search_path = '' as $$
  select u.id, u.name, u.kind from public.social_users u
  where lower(u.name) = lower(p_name) and u.id <> p_me
  limit 2;
$$;

create function public.amigos_send(p_me uuid, p_target uuid)
returns text language plpgsql security definer set search_path = '' as $$
declare v_allow text;
begin
  if p_me = p_target then raise exception 'amigos:cannot_send'; end if;
  select allow_requests into v_allow from public.social_users where id = p_target;
  -- Mismo error si no existe, si hay bloqueo o si no acepta solicitudes (no revelar el motivo).
  if v_allow is null or v_allow = 'nobody' or public.amigos_blocked_between(p_me, p_target) then
    raise exception 'amigos:cannot_send';
  end if;
  if public.amigos_are_friends(p_me, p_target) then raise exception 'amigos:already'; end if;
  if exists (select 1 from public.social_requests where sender_id = p_me and receiver_id = p_target) then
    raise exception 'amigos:already';
  end if;
  -- Solicitud cruzada: se acepta sola.
  if exists (select 1 from public.social_requests where sender_id = p_target and receiver_id = p_me) then
    delete from public.social_requests where sender_id = p_target and receiver_id = p_me;
    insert into public.social_friendships (user_a, user_b) values (least(p_me, p_target), greatest(p_me, p_target));
    return 'friends';
  end if;
  if (select count(*) from public.social_send_log where user_id = p_me and sent_at > now() - interval '1 day') >= 20
     or (select count(*) from public.social_requests where sender_id = p_me) >= 100 then
    raise exception 'amigos:limit';
  end if;
  insert into public.social_requests (sender_id, receiver_id) values (p_me, p_target);
  insert into public.social_send_log (user_id) values (p_me);
  delete from public.social_send_log where sent_at < now() - interval '2 days';
  return 'sent';
end $$;

create function public.amigos_respond(p_me uuid, p_request uuid, p_accept boolean)
returns void language plpgsql security definer set search_path = '' as $$
declare v_sender uuid;
begin
  delete from public.social_requests where id = p_request and receiver_id = p_me
  returning sender_id into v_sender;
  if v_sender is null then raise exception 'amigos:not_found'; end if;
  if p_accept and not public.amigos_blocked_between(p_me, v_sender) then
    insert into public.social_friendships (user_a, user_b)
    values (least(p_me, v_sender), greatest(p_me, v_sender)) on conflict do nothing;
  end if;
end $$;

create function public.amigos_cancel(p_me uuid, p_request uuid)
returns void language sql security definer set search_path = '' as $$
  delete from public.social_requests where id = p_request and sender_id = p_me;
$$;

create function public.amigos_remove(p_me uuid, p_friend uuid)
returns void language sql security definer set search_path = '' as $$
  delete from public.social_friendships where user_a = least(p_me, p_friend) and user_b = greatest(p_me, p_friend);
$$;

create function public.amigos_block(p_me uuid, p_target uuid)
returns void language plpgsql security definer set search_path = '' as $$
begin
  if p_me = p_target or not exists (select 1 from public.social_users where id = p_target) then return; end if;
  insert into public.social_blocks (blocker_id, blocked_id) values (p_me, p_target) on conflict do nothing;
  delete from public.social_friendships where user_a = least(p_me, p_target) and user_b = greatest(p_me, p_target);
  delete from public.social_requests
  where (sender_id = p_me and receiver_id = p_target) or (sender_id = p_target and receiver_id = p_me);
end $$;

create function public.amigos_unblock(p_me uuid, p_target uuid)
returns void language sql security definer set search_path = '' as $$
  delete from public.social_blocks where blocker_id = p_me and blocked_id = p_target;
$$;

create function public.amigos_heartbeat(p_me uuid, p_online boolean)
returns void language sql security definer set search_path = '' as $$
  update public.social_users set online = p_online, last_seen_at = now() where id = p_me;
$$;

create function public.amigos_settings(p_me uuid, p_allow text, p_presence text, p_last_seen text)
returns void language sql security definer set search_path = '' as $$
  update public.social_users
  set allow_requests    = coalesce(p_allow, allow_requests),
      presence_visible  = coalesce(p_presence, presence_visible),
      last_seen_visible = coalesce(p_last_seen, last_seen_visible)
  where id = p_me;
$$;

-- Todo lo que ve la pestaña Amigos, ya filtrado por la privacidad de cada amigo. La última
-- conexión va redondeada a 5 minutos; «en línea» = latido de hace menos de 2 minutos.
create function public.amigos_overview(p_me uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
  select jsonb_build_object(
    'me', (select jsonb_build_object('id', u.id, 'name', u.name, 'kind', u.kind,
             'allowRequests', u.allow_requests, 'presenceVisible', u.presence_visible,
             'lastSeenVisible', u.last_seen_visible)
           from public.social_users u where u.id = p_me),
    'friends', coalesce((
      select jsonb_agg(jsonb_build_object(
               'id', u.id, 'name', u.name, 'kind', u.kind,
               'online', u.presence_visible = 'friends' and u.online
                         and u.last_seen_at > now() - interval '2 minutes',
               'lastSeen', case when u.last_seen_visible = 'friends' and u.last_seen_at is not null
                                then to_timestamp(floor(extract(epoch from u.last_seen_at) / 300) * 300)
                           end)
             order by lower(u.name))
      from public.social_friendships f
      join public.social_users u on u.id = case when f.user_a = p_me then f.user_b else f.user_a end
      where f.user_a = p_me or f.user_b = p_me), '[]'::jsonb),
    'incoming', coalesce((
      select jsonb_agg(jsonb_build_object('requestId', r.id, 'id', u.id, 'name', u.name, 'kind', u.kind)
             order by r.created_at desc)
      from public.social_requests r join public.social_users u on u.id = r.sender_id
      where r.receiver_id = p_me), '[]'::jsonb),
    'outgoing', coalesce((
      select jsonb_agg(jsonb_build_object('requestId', r.id, 'id', u.id, 'name', u.name, 'kind', u.kind)
             order by r.created_at desc)
      from public.social_requests r join public.social_users u on u.id = r.receiver_id
      where r.sender_id = p_me), '[]'::jsonb),
    'blocked', coalesce((
      select jsonb_agg(jsonb_build_object('id', u.id, 'name', u.name, 'kind', u.kind) order by lower(u.name))
      from public.social_blocks b join public.social_users u on u.id = b.blocked_id
      where b.blocker_id = p_me), '[]'::jsonb)
  );
$$;

-- Solo service_role ejecuta estas funciones.
do $$
declare f record;
begin
  for f in
    select p.oid::regprocedure as sig from pg_proc p join pg_namespace n on n.oid = p.pronamespace
    where n.nspname = 'public' and p.proname like 'amigos\_%'
  loop
    execute format('revoke all on function %s from public, anon, authenticated', f.sig);
    execute format('grant execute on function %s to service_role', f.sig);
  end loop;
end $$;
