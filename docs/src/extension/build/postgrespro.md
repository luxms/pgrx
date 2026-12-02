# Building for Postgres Pro

The Luxms fork builds against the selected Postgres Pro installation's headers.
Use that installation's server, client libraries, and development package together.
An extension built for community PostgreSQL or another Postgres Pro edition is not
interchangeable with one built for the target installation.

## Editions and versions

| Edition | Cargo features | Backend tests completed on Linux x86-64 |
| --- | --- | --- |
| Standard | `pg15` or `pg17`, `unsafe-postgres` | 15.12.1 on Astra Linux 1.7; 17.4.1 on RED OS 7.3.6 |
| Enterprise | `pg15` or `pg17`, `xid8` | 15.7.2 on Astra Linux 1.7; 17.11.2 on RED OS 7.3.6 |
| Standard / Enterprise 16 | `pg16` with the edition's feature above | Unverified: no vendor installation or development package available |

These results cover the `pgrx-unit-tests` backend suite, including `cshim` with
`proptest`. Enterprise also passed the full suite in clusters initialized with
transaction IDs above 2^32. These checks do not establish
compatibility with every vendor patch release, architecture, or extension.
The corresponding major-version feature is necessary but is not itself evidence
of Postgres Pro compatibility.

Standard uses 32-bit `TransactionId`. Enterprise uses 64-bit `TransactionId` and
`MultiXactId`, different tuple/page layouts, and its own XID alignment code.
The `xid8` feature enables `unsafe-postgres` and selects the wide Rust wrapper.
The generated bindings reject a mismatch between `xid8` and the headers' XID
width, and reject an incompatible `MultiXactId` representation. The feature
refers to Enterprise's SQL `xid`; it is not required merely to use community
PostgreSQL's separate SQL `xid8` type.

## Configure a development installation

Build `cargo-pgrx` from the same revision as the fork crates used by the extension:

```sh
cargo build --locked --package cargo-pgrx
export PATH="$PWD/target/debug:$PATH"
```

Use an isolated `PGRX_HOME` for each edition and major version. For an Enterprise
17 development installation:

```sh
export PGRX_HOME="$HOME/.pgrx-ent-17"
export PGRX_PG_CONFIG_PATH=/opt/pgpro/ent-17/bin/pg_config
./target/debug/cargo-pgrx pgrx init --pg17 "$PGRX_PG_CONFIG_PATH" --no-run
```

For Standard, select `/opt/pgpro/std-17/bin/pg_config` and a different
`PGRX_HOME`. Substitute `15` for the tested 15 installations. These commands
assume the vendor's default installation paths; use the actual paths on the host.
A relocated installation may also need its `lib` directory in `LD_LIBRARY_PATH`.

In the extension's Cargo manifest, forward the edition feature so `cargo pgrx`
retains it when rebuilding the extension for tests:

```toml
[features]
unsafe-postgres = ["pgrx/unsafe-postgres"]
xid8 = ["pgrx/xid8", "pgrx-tests/xid8"]
```

Keep the extension's usual `pg15`/`pg17` feature forwarding. All pgrx crates,
including the `pgrx-tests` development dependency, must resolve to the same fork
revision. Run the matching CLI with, for example,
`cargo pgrx test pg17 --no-default-features --features xid8` for Enterprise, or
`--features unsafe-postgres` for Standard. Use a writable development installation
and task-owned databases: the test harness installs an extension and creates a
test database.

The tested packages report the community base version through `pg_config
--version`, and vendor details through `--pgpro-version` and `--pgpro-edition`.
They do not need `init --skip-version-check`. That legacy option remains available
for unusual version strings; it does not make incompatible headers or servers
safe to use.

## Working toward upstream support

`unsafe-postgres` permits a vendor ABI marker; it does not repair ABI differences.
For the tested Standard 15 headers, the parser token `PATH` conflicts with the
geometric `PATH` typedef. This fork renames that token only while including the
Postgres Pro 15 grammar header. Packaged GCC LTO scheduling flags also need
normalization before Clang can inspect some installations' headers.

Enterprise additionally needs core changes for header-derived C integer
identities, wide transaction IDs and constants, XID alignment, and conversion
without truncation. A separate extension or adapter crate cannot change pgrx's
internal Rust layouts. Small upstream changes for these contracts are the route
to removing the fork; unmodified upstream Enterprise compatibility is not
established by `unsafe-postgres` or a version override.
