-- Entrar a mundos de un anfitrión TecniStudio (función `sesiones`).
-- Una fila por jugador: el último servidor al que quiso entrar. Sirve una vez y durante 60 s.
create table if not exists public.juego_sesiones (
  user_id uuid primary key references auth.users (id) on delete cascade,
  server_id text not null check (length(server_id) <= 41),
  created_at timestamptz not null default now()
);
alter table public.juego_sesiones enable row level security;
revoke all on public.juego_sesiones from public, anon, authenticated;

create or replace function public.juego_entrar(p_user uuid, p_server text)
returns void language sql security definer set search_path = '' as $$
  insert into public.juego_sesiones as s (user_id, server_id)
  values (p_user, p_server)
  on conflict (user_id) do update set server_id = excluded.server_id, created_at = now();
$$;

create or replace function public.juego_comprobar(p_name text, p_server text)
returns uuid language sql security definer set search_path = '' as $$
  delete from public.juego_sesiones s
   using public.perfiles p
   where lower(p.username) = lower(p_name)
     and s.user_id = p.id
     and s.server_id = p_server
     and s.created_at > now() - interval '60 seconds'
  returning s.user_id;
$$;

revoke all on function public.juego_entrar(uuid, text) from public, anon, authenticated;
revoke all on function public.juego_comprobar(text, text) from public, anon, authenticated;
grant execute on function public.juego_entrar(uuid, text) to service_role;
grant execute on function public.juego_comprobar(text, text) to service_role;
