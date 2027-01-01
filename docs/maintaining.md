# For maintainers

## Invite somebody

On GitHub: Settings, Collaborators, "Add people". A collaborator can push branches and merge, so invite people whose pull requests you already know. Everybody else uses a fork and needs no invitation.

## Protect `master`

Once, in Settings, Branches, "Add branch ruleset" or "Add rule" for `master`:

- Require a pull request before merging, with one approval and a review from code owners. `.github/CODEOWNERS` names the owner for everything.
- Require the checks "Linux" and "Windows" to pass.
- Block force pushes.

In Settings, Advanced Security, switch on "Private vulnerability reporting". `SECURITY.md` points to it.

## Review a pull request

- Do the checks pass on Windows and Linux?
- Does it keep the rules that protect players in `CONTRIBUTING.md`? Look closely at `src/sys`, `src/tune.rs`, `tools` and `.github`.
- New dependency? Is it needed, and does its licence fit? MIT, Apache 2.0, BSD and similar do, GPL does not.
- Are texts short and plain?
- Was it tried on a real PC, and does `docs/testing.md` say so?

## Publish a version

1. Raise the version in `Cargo.toml` and merge.
2. On Linux, run `tools/package-windows.sh` and `tools/package-linux.sh`.
3. Create a release with the tag `vX.Y.Z`. Upload `netlane-setup-x64.exe`, `netlane-windows-x64.zip` and `netlane-linux-x64.tar.gz`. Installed copies look for exactly the first name, so do not upload it only as a zip.
4. Changed `TERMS.txt`? Then raise `TERMS_VERSION` in `tools/installer.nsi`, or people who update do not see it.
