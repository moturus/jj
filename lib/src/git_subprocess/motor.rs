// Copyright 2026 The Jujutsu Authors
// SPDX-License-Identifier: Apache-2.0

use motor_gix::cancellation::Cancellation;
use motor_gix::network::Policy;
use motor_gix::sync;

use super::*;

impl GitSubprocessContext {
    fn motor_remote<T>(
        &self,
        run: impl FnOnce(&mut gix::Repository, &Policy, &Cancellation) -> motor_gix::Result<T>,
    ) -> Result<T, GitSubprocessError> {
        let result = (|| -> motor_gix::Result<T> {
            let mut repo = gix::open(&self.git_dir)?;
            motor_gix::command_config::sanitize(&mut repo)?;
            let cancel = Cancellation::new();
            let ca = self
                .options
                .environment
                .get(std::ffi::OsStr::new("GIT_SSL_CAINFO"))
                .and_then(|value| value.to_str())
                .map(str::to_owned)
                .or_else(|| std::env::var("GIT_SSL_CAINFO").ok())
                .map(|v| format!("http.sslCAInfo={v}"));
            let policy = Policy::new(&ca.as_deref().into_iter().collect::<Vec<_>>(), &cancel)?;
            run(&mut repo, &policy, &cancel)
        })();
        result.map_err(GitSubprocessError::Motor)
    }

    pub(crate) fn spawn_remote_show(
        &self,
        remote: &RemoteName,
    ) -> Result<Option<RefNameBuf>, GitSubprocessError> {
        self.motor_remote(|repo, policy, cancel| {
            Ok(sync::default_branch(repo, remote.as_str(), policy, cancel)?.map(Into::into))
        })
    }

    pub(crate) fn spawn_fetch(
        &self,
        remote: &RemoteName,
        specs: &[RefSpec],
        excluded: &[NegativeRefSpec],
        _: &mut dyn GitSubprocessCallback,
        depth: Option<NonZeroU32>,
    ) -> Result<GitFetchStatus, GitSubprocessError> {
        self.motor_remote(|repo, policy, cancel| {
            let specs: Vec<_> = specs
                .iter()
                .map(|s| sync::FetchSpec {
                    source: s.source.as_deref().expect("fetch refspec has a source"),
                    destination: &s.destination,
                })
                .collect();
            let excluded: Vec<_> = excluded.iter().map(|s| s.source.as_str()).collect();
            let null = gix::ObjectId::null(repo.object_hash());
            Ok(
                match sync::fetch(
                    repo,
                    remote.as_str(),
                    &specs,
                    &excluded,
                    depth,
                    policy,
                    cancel,
                )? {
                    sync::Fetched::Missing(name) => GitFetchStatus::NoRemoteRef(name),
                    sync::Fetched::Updated(refs) => GitFetchStatus::Updates(GitRefUpdates {
                        updated: refs
                            .into_iter()
                            .map(|r| {
                                (
                                    r.name.into(),
                                    Diff::new(r.old.unwrap_or(null), r.new.unwrap_or(null)),
                                )
                            })
                            .collect(),
                        rejected: Vec::new(),
                    }),
                },
            )
        })
    }

    pub(crate) fn spawn_push(
        &self,
        remote: &RemoteName,
        refs: &[RefToPush],
        callback: &mut dyn GitSubprocessCallback,
        options: &GitPushOptions,
    ) -> Result<GitPushStats, GitSubprocessError> {
        self.motor_remote(|repo, policy, cancel| {
            let updates = refs
                .iter()
                .map(|r| {
                    Ok(sync::Update {
                        name: r.refspec.destination.clone(),
                        old: r.expected_location.map(ToOwned::to_owned),
                        new: r
                            .refspec
                            .source
                            .as_ref()
                            .map(|s| gix::ObjectId::from_hex(s.as_bytes()))
                            .transpose()?,
                    })
                })
                .collect::<motor_gix::Result<Vec<_>>>()?;
            let pushed = sync::push(
                repo,
                remote.as_str(),
                &updates,
                &options.remote_push_options,
                policy,
                cancel,
            )?;
            if let Some(warning) = pushed.warning {
                // A display error cannot undo the confirmed receive-pack result.
                let line =
                    format!("Remote confirmed the push before transport cleanup failed: {warning}");
                drop(callback.local_sideband(line.as_bytes(), Some(GitSidebandLineTerminator::Lf)));
            }
            let mut stats = GitPushStats::default();
            for (name, status) in pushed.refs {
                match status {
                    sync::PushStatus::Accepted => stats.pushed.push(name.into()),
                    sync::PushStatus::Stale => stats
                        .rejected
                        .push((name.into(), Some("stale lease".into()))),
                    sync::PushStatus::Rejected(reason) => {
                        stats.remote_rejected.push((name.into(), Some(reason)))
                    }
                }
            }
            Ok(stats)
        })
    }
}

impl GitSubprocessContext {
    fn worktrees(&self) -> motor_gix::Result<PathBuf> {
        Ok(gix::open(&self.git_dir)?
            .common_dir()
            .canonicalize()?
            .join("worktrees"))
    }

    pub(crate) fn spawn_worktree_add(
        &self,
        destination: &Path,
        branch: &str,
    ) -> Result<(), GitSubprocessError> {
        let result = (|| -> motor_gix::Result<()> {
            use std::fs;
            use std::io::Write as _;

            use jj_local_util::file_util::relative_path;
            let admin_root = self.worktrees()?;
            fs::create_dir_all(&admin_root)?;
            fs::create_dir_all(destination)?;
            let destination = destination.canonicalize()?;
            let link = destination.join(".git");
            let admin = admin_root.join(branch);
            // branch is the random unborn name generated by create_worktree().
            if !branch.starts_with("jj-worktree-")
                || !branch
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err("invalid worktree name".into());
            }
            fs::create_dir(&admin)?;
            let install = || -> motor_gix::Result<()> {
                fs::write(admin.join("locked"), "initializing jj workspace\n")?;
                fs::write(admin.join("HEAD"), format!("ref: refs/heads/{branch}\n"))?;
                fs::write(admin.join("commondir"), "../..\n")?;
                fs::write(
                    admin.join("gitdir"),
                    format!("{}\n", relative_path(&admin, &link).display()),
                )?;
                let mut file = tempfile::NamedTempFile::new_in(&destination)?;
                writeln!(
                    file,
                    "gitdir: {}",
                    relative_path(&destination, &admin).display()
                )?;
                file.persist_noclobber(&link)?;
                Ok(())
            };
            if let Err(err) = install() {
                fs::remove_dir_all(&admin).ok();
                return Err(err);
            }
            fs::remove_file(admin.join("locked"))?;
            Ok(())
        })();
        result.map_err(GitSubprocessError::Motor)
    }

    pub(crate) fn motor_worktree_admin(&self, path: &Path) -> Result<PathBuf, GitSubprocessError> {
        let result = (|| -> motor_gix::Result<_> {
            let contents = std::fs::read_to_string(path.join(".git"))?;
            let target = contents
                .trim_end_matches(['\n', '\r'])
                .strip_prefix("gitdir: ")
                .ok_or("invalid worktree gitfile")?;
            let admin = path.join(target).canonicalize()?;
            if admin.parent() != Some(self.worktrees()?.as_path()) {
                return Err("unrelated worktree admin directory".into());
            }
            Ok(admin)
        })();
        result.map_err(GitSubprocessError::Motor)
    }

    pub(crate) fn spawn_worktree_repair(&self, path: &Path) -> Result<(), GitSubprocessError> {
        let admin = self.motor_worktree_admin(path)?;
        let result = (|| -> motor_gix::Result<()> {
            use std::io::Write as _;

            use jj_local_util::file_util::persist_temp_file;
            use jj_local_util::file_util::relative_path;
            let link = path.canonicalize()?.join(".git");
            let mut temp = tempfile::NamedTempFile::new_in(&admin)?;
            writeln!(temp, "{}", relative_path(&admin, &link).display())?;
            persist_temp_file(temp, admin.join("gitdir"))?;
            Ok(())
        })();
        result.map_err(GitSubprocessError::Motor)
    }

    pub(crate) fn motor_prune_worktree(
        admin: &Path,
        link: &Path,
    ) -> Result<(), GitSubprocessError> {
        let result = (|| -> motor_gix::Result<()> {
            if admin.join("locked").try_exists()? || link.try_exists()? {
                return Ok(());
            }
            let backlink = std::fs::read_to_string(admin.join("gitdir"))?;
            let backlink = admin.join(backlink.trim_end_matches(['\r', '\n']));
            // Compare parents because the workspace's .git file has just been removed.
            if backlink.file_name() == link.file_name()
                && backlink.parent().ok_or("invalid gitdir")?.canonicalize()?
                    == link.parent().ok_or("invalid workspace")?.canonicalize()?
            {
                std::fs::remove_dir_all(admin)?;
            }
            Ok(())
        })();
        result.map_err(GitSubprocessError::Motor)
    }
}
