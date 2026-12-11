-- ============================================================================
-- Wavly Social, Share & Cloud Sync Permissions Schema (v1.16.1)
-- Paste & Run ONCE in Supabase Dashboard → SQL Editor → New Query
-- Fixes HTTP 401 / 403 (Postgres 42501 permission denied) across ALL 4 tables!
-- ============================================================================

-- 0. Ensure anon & authenticated roles can access schema public
grant usage on schema public to anon, authenticated;

-- 1. Cloud Sync Table (ensure table + RLS + GRANTs exist for authenticated users)
create table if not exists public.user_libraries (
  user_id uuid primary key references auth.users(id) on delete cascade,
  data jsonb not null default '{}'::jsonb,
  updated_at timestamptz not null default now()
);

alter table public.user_libraries enable row level security;

drop policy if exists "Users can read own library" on public.user_libraries;
create policy "Users can read own library"
  on public.user_libraries for select
  using (auth.uid() = user_id);

drop policy if exists "Users can insert own library" on public.user_libraries;
create policy "Users can insert own library"
  on public.user_libraries for insert
  with check (auth.uid() = user_id);

drop policy if exists "Users can update own library" on public.user_libraries;
create policy "Users can update own library"
  on public.user_libraries for update
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can delete own library" on public.user_libraries;
create policy "Users can delete own library"
  on public.user_libraries for delete
  using (auth.uid() = user_id);

grant select, insert, update, delete on table public.user_libraries to authenticated;


-- 2. Custom User Profiles
create table if not exists public.user_profiles (
  user_id uuid primary key references auth.users(id) on delete cascade,
  username text not null,
  display_name text not null,
  bio text not null default '',
  avatar_url text,
  banner_url text,
  is_public boolean not null default true,
  updated_at timestamptz not null default now(),
  constraint user_profiles_username_format check (username ~ '^[a-z0-9._]{3,24}$')
);

create unique index if not exists user_profiles_username_lower_uidx
  on public.user_profiles (lower(username));

alter table public.user_profiles enable row level security;

drop policy if exists "Public profiles are viewable by everyone" on public.user_profiles;
create policy "Public profiles are viewable by everyone"
  on public.user_profiles for select
  using (is_public = true or auth.uid() = user_id);

drop policy if exists "Users can insert own profile" on public.user_profiles;
create policy "Users can insert own profile"
  on public.user_profiles for insert
  with check (auth.uid() = user_id);

drop policy if exists "Users can update own profile" on public.user_profiles;
create policy "Users can update own profile"
  on public.user_profiles for update
  using (auth.uid() = user_id)
  with check (auth.uid() = user_id);

drop policy if exists "Users can delete own profile" on public.user_profiles;
create policy "Users can delete own profile"
  on public.user_profiles for delete
  using (auth.uid() = user_id);

grant select on table public.user_profiles to anon, authenticated;
grant insert, update, delete on table public.user_profiles to authenticated;


-- 3. User Follow Graph
create table if not exists public.user_follows (
  follower_id uuid not null references auth.users(id) on delete cascade,
  following_id uuid not null references auth.users(id) on delete cascade,
  created_at timestamptz not null default now(),
  primary key (follower_id, following_id),
  constraint user_follows_no_self check (follower_id <> following_id)
);

create index if not exists user_follows_following_idx on public.user_follows (following_id);
create index if not exists user_follows_follower_idx on public.user_follows (follower_id);

alter table public.user_follows enable row level security;

drop policy if exists "Follow graph is readable" on public.user_follows;
create policy "Follow graph is readable"
  on public.user_follows for select
  using (true);

drop policy if exists "Users can follow others" on public.user_follows;
create policy "Users can follow others"
  on public.user_follows for insert
  with check (auth.uid() = follower_id);

drop policy if exists "Users can unfollow others" on public.user_follows;
create policy "Users can unfollow others"
  on public.user_follows for delete
  using (auth.uid() = follower_id);

grant select on table public.user_follows to anon, authenticated;
grant insert, delete on table public.user_follows to authenticated;


-- 4. Spotify-Style Shared Playlists
create table if not exists public.shared_playlists (
  id text primary key,
  owner_id uuid not null references auth.users(id) on delete cascade,
  source_playlist_id text not null,
  name text not null,
  description text not null default '',
  cover_image text,
  tracks jsonb not null default '[]'::jsonb,
  is_public boolean not null default true,
  updated_at timestamptz not null default now(),
  constraint shared_playlists_owner_source_unique unique (owner_id, source_playlist_id)
);

create index if not exists shared_playlists_owner_idx on public.shared_playlists (owner_id);

alter table public.shared_playlists enable row level security;

drop policy if exists "Public shared playlists are readable" on public.shared_playlists;
create policy "Public shared playlists are readable"
  on public.shared_playlists for select
  using (is_public = true or auth.uid() = owner_id);

drop policy if exists "Owners can insert shared playlists" on public.shared_playlists;
create policy "Owners can insert shared playlists"
  on public.shared_playlists for insert
  with check (auth.uid() = owner_id);

drop policy if exists "Owners can update shared playlists" on public.shared_playlists;
create policy "Owners can update shared playlists"
  on public.shared_playlists for update
  using (auth.uid() = owner_id)
  with check (auth.uid() = owner_id);

drop policy if exists "Owners can delete shared playlists" on public.shared_playlists;
create policy "Owners can delete shared playlists"
  on public.shared_playlists for delete
  using (auth.uid() = owner_id);

grant select on table public.shared_playlists to anon, authenticated;
grant insert, update, delete on table public.shared_playlists to authenticated;
