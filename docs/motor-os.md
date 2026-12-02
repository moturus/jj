# Jujutsu and gix on Motor OS

**Motor's Git implementation supports jj's everyday local and remote workflows.**
`jj` implements change IDs, snapshots, revsets, templates, history rewriting,
conflicts and undo. It stores the operation log and extra metadata in `.jj`
and reads and writes Git objects and refs with gitoxide. For example, jj can
rebase a change and its descendants, split selected hunks and undo either
operation. None of these needs a corresponding command in the gix CLI.
[Jujutsu architecture](https://github.com/jj-vcs/jj/blob/v0.47.1/docs/technical/architecture.md)

## Build and use

The port is based on jj v0.47.1 (`d16ee1fc`) on the `motor-os` branch.
Its Git backend uses the standalone `motor-gix` library for transport and pack
maintenance. jj locks the library at `34c0ebe7`. Both jj and gix resolve the
Motor gitoxide branch `gix-moturus-cli` at `69ab532c` (gix 0.86). Lorry
uses the same revision. The toolchain checks the jj and gix lockfiles together.

The Motor jj release compiles Tokio at `f9d26ea8`, matching `httpd-axum` and
`russhd`, and Crossterm at `14a7612f`, matching `red`, `rmux` and `rush`.
jj also pins Mio at `907466ac`, the revision used by `httpd-axum` and `russhd`.
Mio is inactive with jj's Motor release features.

From the `motor-os-toolchain` checkout, run `./build-toolchain.sh --dev --jj ../jj`
to build the local port. The release recipe selects its jj fork and branch in
`versions.sh`. The toolchain cross-compiles and strips the executable and puts
it in `images/jj/user/bin/dev/jj` in the native archive. Run the archive's
`install.sh` inside Motor OS to install jj and gix in `/user/bin/dev`.
The Linux cross toolchain provides the compiler and sysroot.

Set `user.name` and `user.email` with `jj config set --user` before publishing.
`jj git init` creates a colocated workspace shared with gix. Use
`jj git init --no-colocate` for a private Git store or `jj git clone URL` for a remote.

`jj config path --user` defaults to `/user/.config/jj/config.toml` for
Interactive and `/none/cfg/jj/config.toml` for None. An absolute
`XDG_CONFIG_HOME` overrides the configuration directory for either role.
jj keeps secure per-repo and workspace settings under the same `jj` directory.
Motor skips the Linux system configuration under `/etc/jj/`.

## What works in jj

| Area | Motor implementation and evidence |
| --- | --- |
| Local history | Native file identity, locking, atomic temporary-file publication and executable bits support jj's working copy and stores. Overlapping commands wait for the workspace lock and for the Git import/export lock shared by linked colocated workspaces. jj keeps its lock files in `.jj` after release, because Motor frees an unlinked file while a waiter still holds it open. Parallel `jj run` workers using separate scratch workspaces passed. Guest tests covered both layouts, commit, bookmarks, interactive split, conflicting rebase, conflict resolution, undo and the operation log. Motor gix read the exported history. |
| Checkout and interaction | Red is the default text editor and jj's terminal selector supports hunk editing. Motor jj runs `less -FR` through `PATH`. The system applet handles indexed and RGB colors, prints short output in place and pages long output. Redirected output is plain by default. The guest also exercised Red, sparse checkout, executable entries and Git symlinks. Motor represents a Git symlink as a regular file containing its target. |
| Multiple workspaces | jj can share its store with a second private or colocated workspace. The native port writes Git linked-worktree metadata. Adding and forgetting a linked workspace left its sibling usable. jj honors the gix worktree lock and unfinished-operation markers. |
| Clone and fetch | The shared Rust API discovers remote HEAD, fetches selected bookmarks and tags into jj's per-remote namespace, and prunes within that selection. Guest tests covered HTTPS and SSH, shallow HTTPS clone, empty and non-main remotes, annotated tags, selective pruning and repeat fetches. Local shallow clone and push to a bare store also passed. A fetch from a shallow local repository adds a shallow boundary only where the destination's refs do not already retain the commit. |
| Push | jj submits the expected old ID and requested new ID for each ref. One receive-pack exchange can publish multiple bookmarks or delete refs. The guest pushed over HTTPS and SSH to host Git. A mixed push preserved the host's concurrent edit, published the independent bookmark and recorded only the confirmed update in jj. An annotated tag kept its exact tag object ID across HTTPS fetch and SSH push. Host `git fsck --strict` passed. |
| Maintenance | `jj util gc` expires jj metadata and maintains Git retention refs. The native compactor packs older loose objects and checks the installed index before removing the loose copies. The guest restored an older operation after GC. Host Git verified a guest-created SHA-256 pack with no remaining loose copies. Unreachable packed objects currently remain on disk. |

Network remotes use HTTPS or SSH. HTTPS prompts for a password or token when
required, so a private HTTPS remote needs a terminal. Git credential helpers
and custom SSH commands are ignored. SSH uses Motor's key and known-hosts
files. For a private CA, set `GIT_SSL_CAINFO` to the certificate file.
A test server accepted a push and dropped the reply. jj reported an unknown
outcome and left its tracking ref unchanged. Fetch and inspect the remote
before retrying in this case. Local pushes target a full bare
repository with no receive hooks or receive policy. Repositories with those
requirements can be served over SSH or HTTPS.
Native transport and pack maintenance live in the standalone gix repository. <https://github.com/moturus/gix>

## What remains

| Scope | Remaining work and effect |
| --- | --- |
| Standalone gix | gix has init, status, add, restore, commit, checkout, branches, lightweight tags, diff, patch application, three-way merge, pull with rebase and HTTPS/SSH sync. Its push command still takes one refspec. Standalone rebase, interactive staging, three-way patch application, stash and broader branch/tag management remain CLI gaps. They do not block the corresponding jj workflows. <https://github.com/moturus/gix> |
| Working copy and terminal | Watchman is disabled, so jj scans the working copy. The system pager supports colored output and scrolling. Linux less's `/` search and jj's `:builtin` pager are unavailable on Motor. |
| Signing | Commit signing and signature verification require external tools. The release image's `ssh-keygen` lacks the `-Y` operations jj uses, and the image ships neither `gpg` nor `gpgsm`. All three signing backends failed in the guest with the stock tools. |
| Larger repositories | Publishing new commits over the network requires a full SHA-1 repository. Outgoing packs contain whole objects and are limited to 65,536 objects and 128 MiB. Each HTTPS response and SSH session also has a 128 MiB cap. SHA-256 network push, delta compression, and larger transfers remain open. |
| Maintenance and integrations | `jj util gc` leaves unreachable packed Git objects on disk. The native transport lacks jj's detailed transfer progress display. Gerrit uploads against a real server and interactive cancellation during a large transfer still need guest coverage. Upstream limits on partial clones, LFS and submodule checkout also apply. [Upstream Git compatibility](https://github.com/jj-vcs/jj/blob/v0.47.1/docs/git-compatibility.md) |
| Building on the guest | The shipped build route cross-compiles jj on the host. Rebuilding jj entirely inside Motor OS with Lorry is separate work. |

The 1.99.1-4-dev native archive passed the local, HTTPS and SSH workflows on
a standard QEMU guest. The test compared the installed executable with the
toolchain build after Motor OS repackaged the archive. On the
rebuilt release image, a terminal trace showed both `jj -h` and
`jj log -r 'all()'` spawning `less -FR`. Tests covered scrolling to the end of
help and a long graph, indexed and RGB colors, `NO_COLOR`, redirected output
and a `JJ_PAGER` override. The cross-system runner also
exercises jj with the local HTTPS and SSH Git servers used for gix. It checks
overlapping commands, stale leases, partial push success, deletion, retained history after GC and
refusal to edit a worktree with an unfinished gix operation. Motor OS keeps
the host-side workflow in `src/tests/jj-workflow.sh`. Its `full-test.sh` runs
the workflow against the installed executable.

On Motor OS, jj reuses an existing content-addressed file when it writes the
same view, operation or index data again. In a guest test, a reader held a
view open across `jj op restore` and read the original bytes afterward.
