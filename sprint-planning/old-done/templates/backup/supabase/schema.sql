create table if not exists brainiak_backup_manifests (
  id uuid primary key default gen_random_uuid(),
  device_id text not null,
  workspace_id text not null,
  backup_type text not null,
  schema_version integer not null,
  app_version text not null,
  encrypted_size_bytes bigint not null,
  payload_hash text not null,
  created_at timestamptz not null default now()
);

create table if not exists brainiak_backup_chunks (
  id uuid primary key default gen_random_uuid(),
  manifest_id uuid not null references brainiak_backup_manifests(id) on delete cascade,
  device_id text not null,
  workspace_id text not null,
  sequence integer not null,
  encrypted_payload bytea not null,
  payload_hash text not null,
  created_at timestamptz not null default now()
);
