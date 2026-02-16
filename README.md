# pg_data_branching

postgres extension for instant database branching via copy-on-write filesystem snapshots.

supports btrfs and zfs. auto-detects the filesystem under PGDATA and uses the appropriate backend.

inspired by [pg_branch](https://github.com/NAlexPear/pg_branch) (btrfs-only). this project adds zfs support and auto-detection.

## how it works

`pg_data_branching` adds a `branch()` function to postgres. when called, it:

1. detects whether PGDATA sits on btrfs or zfs
2. creates a filesystem-level snapshot of the template database
3. registers the new database in `pg_database`

because both btrfs and zfs use copy-on-write, the snapshot is near-instant regardless of database size.

## usage

```sql
CREATE EXTENSION pg_data_branching;

-- branch from template1 (default)
SELECT branch('my_branch');

-- branch from a specific database
SELECT branch('staging', 'production');

-- check which filesystem is detected
SELECT branch_fs_type();
```

## requirements

- postgres 14-17
- PGDATA on btrfs or zfs
- rust toolchain + cargo-pgrx for building

### btrfs

```bash
# needs libbtrfsutil headers
apt install libbtrfs-dev libbtrfsutil-dev
```

### zfs

```bash
# needs zfs cli tools
apt install zfsutils-linux
```

## building

```bash
cargo install cargo-pgrx
cargo pgrx init --pg14 $(which pg_config)
cargo pgrx install --release
```

## limitations

- experimental — not production-ready
- zfs backend shells out to `zfs` cli (requires permissions)
- btrfs backend uses `libbtrfsutil` directly (faster, no shell)
- catalog entry is minimal — some pg_database fields are hardcoded
- no cleanup command yet (use `DROP DATABASE` normally)

## license

MIT
