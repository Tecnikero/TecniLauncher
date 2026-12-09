-- Chat v1 de KeroLauncher Next: solo texto, solo entre amigos, se borra a los 30 días.
-- Mismo modelo que Amigos v1: RLS sin políticas y funciones solo para service_role (la Edge
-- Function `social` las llama con el usuario ya verificado). El texto se guarda tal cual y la
-- app lo muestra como texto plano; nada se interpreta ni se ejecuta.

create table public.social_messages (
  id          bigint generated always as identity primary key,
  sender_id   uuid not null references public.social_users (id) on delete cascade,
  receiver_id uuid not null references public.social_users (id) on delete cascade,
  body        text not null check (char_length(body) between 1 and 500),
  created_at  timestamptz not null default now(),
  read_at     timestamptz,
  check (sender_id <> receiver_id)
);
create index social_messages_pair_idx on public.social_messages (least(sender_id, receiver_id), greatest(sender_id, receiver_id), id);
create index social_messages_unread_idx on public.social_messages (receiver_id) where read_at is null;
create index social_messages_created_idx on public.social_messages (created_at);

create table public.social_reports (
  id          bigint generated always as identity primary key,
  reporter_id uuid not null references public.social_users (id) on delete cascade,
  reported_id uuid not null references public.social_users (id) on delete cascade,
  reason      text not null check (reason in ('spam', 'acoso', 'inapropiado', 'otro')),
  -- Copia de los últimos mensajes del reportado al reportante, para revisar aunque se borren.
  evidence    jsonb not null default '[]'::jsonb,
  created_at  timestamptz not null default now(),
  check (reporter_id <> reported_id)
);

alter table public.social_messages enable row level security;
alter table public.social_reports  enable row level security;
revoke all on public.social_messages, public.social_reports from anon, authenticated;

create function public.amigos_chat_send(p_me uuid, p_to uuid, p_body text)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare v_body text := btrim(p_body); v_row public.social_messages;
begin
  if v_body is null or char_length(v_body) = 0 or char_length(v_body) > 500 then
    raise exception 'amigos:bad_message';
  end if;
  if not public.amigos_are_friends(p_me, p_to) or public.amigos_blocked_between(p_me, p_to) then
    raise exception 'amigos:not_friends';
  end if;
  if (select count(*) from public.social_messages
      where sender_id = p_me and created_at > now() - interval '1 minute') >= 20 then
    raise exception 'amigos:slow_down';
  end if;
  insert into public.social_messages (sender_id, receiver_id, body)
  values (p_me, p_to, v_body) returning * into v_row;
  -- Limpieza: mensajes de más de 30 días (poco a poco, en cada envío).
  delete from public.social_messages
  where id in (select id from public.social_messages
               where created_at < now() - interval '30 days' limit 200);
  return jsonb_build_object('id', v_row.id, 'mine', true, 'body', v_row.body, 'at', v_row.created_at);
end $$;

-- Mensajes con un amigo después de `p_after` (0 = los últimos 100). Marca como leídos los recibidos.
create function public.amigos_chat_list(p_me uuid, p_friend uuid, p_after bigint)
returns jsonb language plpgsql security definer set search_path = '' as $$
declare v jsonb;
begin
  if not public.amigos_are_friends(p_me, p_friend) then raise exception 'amigos:not_friends'; end if;
  select coalesce(jsonb_agg(jsonb_build_object('id', m.id, 'mine', m.sender_id = p_me,
                                               'body', m.body, 'at', m.created_at) order by m.id), '[]'::jsonb)
  into v
  from (select * from public.social_messages
        where least(sender_id, receiver_id) = least(p_me, p_friend)
          and greatest(sender_id, receiver_id) = greatest(p_me, p_friend)
          and id > coalesce(p_after, 0)
          and created_at > now() - interval '30 days'
        order by id desc limit 100) m;
  update public.social_messages set read_at = now()
  where receiver_id = p_me and sender_id = p_friend and read_at is null;
  return v;
end $$;

-- No leídos por amigo: { "<id>": n }.
create function public.amigos_chat_unread(p_me uuid)
returns jsonb language sql stable security definer set search_path = '' as $$
  select coalesce(jsonb_object_agg(sender_id, n), '{}'::jsonb)
  from (select sender_id, count(*) as n from public.social_messages
        where receiver_id = p_me and read_at is null and created_at > now() - interval '30 days'
          and public.amigos_are_friends(p_me, sender_id)
        group by sender_id) x;
$$;

create function public.amigos_report(p_me uuid, p_target uuid, p_reason text)
returns void language plpgsql security definer set search_path = '' as $$
begin
  if p_me = p_target or not exists (select 1 from public.social_users where id = p_target) then return; end if;
  if (select count(*) from public.social_reports
      where reporter_id = p_me and created_at > now() - interval '1 day') >= 10 then
    raise exception 'amigos:limit';
  end if;
  insert into public.social_reports (reporter_id, reported_id, reason, evidence)
  values (p_me, p_target, p_reason, coalesce((
    select jsonb_agg(jsonb_build_object('body', body, 'at', created_at) order by id)
    from (select id, body, created_at from public.social_messages
          where sender_id = p_target and receiver_id = p_me order by id desc limit 30) m), '[]'::jsonb));
end $$;

do $$
declare f record;
begin
  for f in
    select p.oid::regprocedure as sig from pg_proc p join pg_namespace n on n.oid = p.pronamespace
    where n.nspname = 'public' and p.proname in ('amigos_chat_send', 'amigos_chat_list', 'amigos_chat_unread', 'amigos_report')
  loop
    execute format('revoke all on function %s from public, anon, authenticated', f.sig);
    execute format('grant execute on function %s to service_role', f.sig);
  end loop;
end $$;
