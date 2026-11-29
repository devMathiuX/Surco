-- Surco: tablas de sincronización (cuentas + PC <-> celular).
--
-- Cada tabla tiene las mismas columnas de sync:
--   user_id    dueño de la fila (lo pone auth.uid(), RLS no deja ver ajenas)
--   updated_at ms Unix del cliente que hizo el cambio; gana el más nuevo
--   deleted    borrado con marca (no se borra de verdad, así viaja a los otros equipos)
--   server_at  reloj del servidor; el cliente trae lo que cambió desde su último cursor
--
-- Genérico: sync_touch() y sync_enable() sirven igual para cualquier app.

create or replace function public.sync_touch() returns trigger
language plpgsql set search_path = '' as $$
begin
  if tg_op = 'UPDATE' then
    -- Nunca pisar algo más nuevo con algo más viejo.
    if new.updated_at < old.updated_at then
      return null;
    end if;
    new.user_id := old.user_id;
  end if;
  new.server_at := clock_timestamp();
  return new;
end $$;

create or replace function public.sync_enable(t regclass) returns void
language plpgsql set search_path = '' as $$
begin
  execute format('alter table %s enable row level security', t);
  execute format('revoke all on %s from anon', t);
  execute format('grant select, insert, update, delete on %s to authenticated', t);
  execute format(
    'create policy own on %s for all to authenticated
       using ((select auth.uid()) = user_id)
       with check ((select auth.uid()) = user_id)', t);
  execute format(
    'create trigger sync_touch before insert or update on %s
       for each row execute function public.sync_touch()', t);
  execute format(
    'create index on %s (user_id, server_at)', t);
end $$;
revoke all on function public.sync_enable(regclass) from public, anon, authenticated;

create table public.playlists (
  user_id    uuid not null default auth.uid() references auth.users (id) on delete cascade,
  id         text not null,
  name       text not null,
  source     text not null,
  position   integer not null,
  tracks     jsonb not null default '[]',
  updated_at bigint not null,
  deleted    boolean not null default false,
  server_at  timestamptz not null default now(),
  primary key (user_id, id)
);

-- Sin uso: las favoritas terminaron siendo una playlist más (id 'favoritos').
create table public.favorites (
  user_id    uuid not null default auth.uid() references auth.users (id) on delete cascade,
  track_key  text not null,
  track      jsonb not null,
  updated_at bigint not null,
  deleted    boolean not null default false,
  server_at  timestamptz not null default now(),
  primary key (user_id, track_key)
);

create table public.manual_matches (
  user_id    uuid not null default auth.uid() references auth.users (id) on delete cascade,
  key        text not null,
  youtube_id text not null,
  data       jsonb not null,
  updated_at bigint not null,
  deleted    boolean not null default false,
  server_at  timestamptz not null default now(),
  primary key (user_id, key)
);

create table public.history (
  user_id     uuid not null default auth.uid() references auth.users (id) on delete cascade,
  uid         text not null,
  played_at   bigint not null,
  playlist_id text,
  track       jsonb not null,
  youtube_id  text,
  updated_at  bigint not null,
  deleted     boolean not null default false,
  server_at   timestamptz not null default now(),
  primary key (user_id, uid)
);

create table public.settings (
  user_id    uuid not null default auth.uid() references auth.users (id) on delete cascade,
  key        text not null,
  value      text not null,
  updated_at bigint not null,
  deleted    boolean not null default false,
  server_at  timestamptz not null default now(),
  primary key (user_id, key)
);

select public.sync_enable('public.playlists');
select public.sync_enable('public.favorites');
select public.sync_enable('public.manual_matches');
select public.sync_enable('public.history');
select public.sync_enable('public.settings');

-- Historial: se queda con las últimas 5.000 por usuario (como en el equipo).
create or replace function public.trim_history() returns void
language sql security invoker set search_path = '' as $$
  delete from public.history h
  where h.user_id = (select auth.uid())
    and h.uid in (
      select uid from public.history
      where user_id = (select auth.uid())
      order by played_at desc
      offset 5000
    );
$$;
revoke all on function public.trim_history() from public, anon;
grant execute on function public.trim_history() to authenticated;

-- "Borrar mis datos de la nube": borra la cuenta y, en cascada, todas sus filas.
create or replace function public.delete_my_account() returns void
language sql security definer set search_path = '' as $$
  delete from auth.users where id = (select auth.uid());
$$;
revoke all on function public.delete_my_account() from public, anon;
grant execute on function public.delete_my_account() to authenticated;
