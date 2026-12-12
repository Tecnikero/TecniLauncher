-- Amigos: menos llamadas y menos escrituras. Compatible con Next 0.1.1 a 0.1.3.

-- Límite de `overview`: 0.1.1 a 0.1.3 lo piden en bucle con Amigos abierto. Esas versiones paran
-- al recibir un error y reintentan al minuto, así que el límite corta el bucle.
alter table public.social_users
  add column overview_minute timestamptz,
  add column overview_count  integer not null default 0;

-- Antes escribía en cada llamada; ahora solo si es nuevo o cambió de nombre.
create or replace function public.amigos_identity_tecni(p_user uuid)
returns uuid language plpgsql security definer set search_path = '' as $$
declare v_name text; v_id uuid;
begin
  select username into v_name from public.perfiles where id = p_user;
  if v_name is null then raise exception 'amigos:no_profile'; end if;
  select id into v_id from public.social_users where tecni_user = p_user and name = v_name;
  if v_id is not null then return v_id; end if;
  insert into public.social_users (kind, tecni_user, name)
  values ('tecnistudio', p_user, v_name)
  on conflict (tecni_user) do update set name = excluded.name
  returning id into v_id;
  return v_id;
end $$;

-- «En línea» pasa a ser un latido de hace menos de 5 minutos (el latido es más espaciado).
create or replace function public.amigos_overview(p_me uuid)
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
                         and u.last_seen_at > now() - interval '5 minutes',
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

create function public.amigos_overview_limited(p_me uuid)
returns jsonb language plpgsql security definer set search_path = '' as $$
begin
  update public.social_users
  set overview_count  = case when overview_minute = date_trunc('minute', now()) then overview_count + 1 else 1 end,
      overview_minute = date_trunc('minute', now())
  where id = p_me
    and (overview_minute is distinct from date_trunc('minute', now()) or overview_count < 10);
  if not found then raise exception 'amigos:slow_down'; end if;
  return public.amigos_overview(p_me);
end $$;

-- Latido y no leídos en una sola llamada.
create function public.amigos_beat(p_me uuid, p_online boolean)
returns jsonb language plpgsql security definer set search_path = '' as $$
begin
  perform public.amigos_heartbeat(p_me, p_online);
  return jsonb_build_object(
    'ok', true,
    'unread', public.amigos_chat_unread(p_me),
    'friendsOnline', (
      select count(*)
      from public.social_friendships f
      join public.social_users u on u.id = case when f.user_a = p_me then f.user_b else f.user_a end
      where (f.user_a = p_me or f.user_b = p_me)
        and u.presence_visible = 'friends' and u.online
        and u.last_seen_at > now() - interval '5 minutes'));
end $$;

revoke all on function public.amigos_overview_limited(uuid) from public, anon, authenticated;
revoke all on function public.amigos_beat(uuid, boolean) from public, anon, authenticated;
grant execute on function public.amigos_overview_limited(uuid) to service_role;
grant execute on function public.amigos_beat(uuid, boolean) to service_role;
