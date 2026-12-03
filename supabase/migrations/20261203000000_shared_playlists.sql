-- Surco: playlists compartidas con un link.
--
-- Compartir guarda una copia de la playlist con un código corto al azar.
-- Cualquiera que tenga el código (el link) puede leerla, con o sin cuenta;
-- nadie puede listar las compartidas. Compartir pide cuenta, y volver a
-- compartir la misma playlist actualiza la copia y mantiene el link.

create table public.shared_playlists (
  code        text primary key,
  owner       uuid not null references auth.users (id) on delete cascade,
  playlist_id text not null,
  name        text not null,
  tracks      jsonb not null,
  created_at  timestamptz not null default now(),
  updated_at  timestamptz not null default now(),
  unique (owner, playlist_id)
);

-- Solo se entra por las funciones de abajo.
alter table public.shared_playlists enable row level security;
revoke all on public.shared_playlists from public, anon, authenticated;

-- Código de 10 letras/números (~59 bits): no se puede adivinar.
create or replace function public.shared_code() returns text
language plpgsql volatile set search_path = '' as $$
declare
  alphabet constant text := 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789';
  bytes bytea := uuid_send(gen_random_uuid()) || uuid_send(gen_random_uuid());
  out text := '';
begin
  for i in 0..9 loop
    out := out || substr(alphabet, 1 + (get_byte(bytes, i) % length(alphabet)), 1);
  end loop;
  return out;
end $$;
revoke all on function public.shared_code() from public, anon, authenticated;

-- Comparte (o actualiza) una playlist del usuario y devuelve su código.
create or replace function public.share_playlist(
  p_playlist_id text, p_name text, p_tracks jsonb
) returns text
language plpgsql security definer set search_path = '' as $$
declare
  me uuid := (select auth.uid());
  c text;
begin
  if me is null then
    raise exception 'hace falta una cuenta para compartir' using errcode = '42501';
  end if;
  if jsonb_typeof(p_tracks) <> 'array'
     or jsonb_array_length(p_tracks) > 10000
     or octet_length(p_tracks::text) > 4000000
     or length(p_name) > 200
     or length(p_playlist_id) > 200 then
    raise exception 'playlist demasiado grande' using errcode = '22023';
  end if;

  select code into c from public.shared_playlists
  where owner = me and playlist_id = p_playlist_id;
  if c is not null then
    update public.shared_playlists
    set name = p_name, tracks = p_tracks, updated_at = now()
    where code = c;
    return c;
  end if;

  if (select count(*) from public.shared_playlists where owner = me) >= 500 then
    raise exception 'demasiadas playlists compartidas' using errcode = '54000';
  end if;
  loop
    c := public.shared_code();
    begin
      insert into public.shared_playlists (code, owner, playlist_id, name, tracks)
      values (c, me, p_playlist_id, p_name, p_tracks);
      return c;
    exception when unique_violation then
      -- Mismo código por casualidad: se prueba otro.
    end;
  end loop;
end $$;
revoke all on function public.share_playlist(text, text, jsonb) from public, anon;
grant execute on function public.share_playlist(text, text, jsonb) to authenticated;

-- Lee una playlist compartida por su código (sin cuenta también).
create or replace function public.shared_playlist(p_code text) returns jsonb
language sql stable security definer set search_path = '' as $$
  select jsonb_build_object('name', name, 'tracks', tracks, 'updated_at', updated_at)
  from public.shared_playlists where code = p_code;
$$;
revoke all on function public.shared_playlist(text) from public;
grant execute on function public.shared_playlist(text) to anon, authenticated;

-- Deja de compartir: el link deja de andar.
create or replace function public.unshare_playlist(p_playlist_id text) returns void
language sql security definer set search_path = '' as $$
  delete from public.shared_playlists
  where owner = (select auth.uid()) and playlist_id = p_playlist_id;
$$;
revoke all on function public.unshare_playlist(text) from public, anon;
grant execute on function public.unshare_playlist(text) to authenticated;
