# For maintainers

## Invite somebody

On GitHub: Settings, Collaborators, "Add people". A collaborator can push branches and merge, so invite people whose pull requests you already know. Everybody else uses a fork and needs no invitation.

## Get an e-mail for all feedback

Feedback from netlane becomes an issue: a problem, an idea or an opinion. GitHub sends an e-mail to the owner by itself, because the forms in `.github/ISSUE_TEMPLATE` assign every issue to them. Everybody else in the team switches it on once:

1. On the page of the repository, click "Watch", "Custom", tick "Issues" (and "Pull requests" if you review), then "Apply".
2. In your own GitHub Settings, "Notifications", choose "Email" for "Watching" and "Participating".

To also assign somebody else, add the name to `assignees` in the forms. Only people with access to the repository can be assigned. Real teams, such as `@company/support`, exist only in a GitHub organisation.

## Protect `master`

Once, in Settings, Branches, "Add branch ruleset" or "Add rule" for `master`:

- Require a pull request before merging, with one approval and a review from code owners. `.github/CODEOWNERS` names the owner for everything.
- Block force pushes.

In Settings, Advanced Security, switch on "Private vulnerability reporting". `SECURITY.md` points to it.

## Checks on GitHub

`.github/workflows/check.yml` runs `./init.sh` on Windows and Linux. On 1 January 2027, GitHub refused to start it: "your account is locked due to a billing issue". So it starts only by hand and has never run through.

Once GitHub Settings, "Billing and licensing" shows no problem any more:

1. Open the tab Actions, "Check", "Run workflow". It is free for public repositories.
2. If it passes, replace `workflow_dispatch:` with `push:` and `pull_request:`.
3. Require the checks "Linux" and "Windows" in the rule for `master`.

## Review a pull request

- Does `./init.sh` pass with the change? Read scripts and `build.rs` in it before you run it on your PC.
- Does it keep the rules that protect players in `CONTRIBUTING.md`? Look closely at `src/sys`, `src/tune.rs`, `tools` and `.github`.
- New dependency? Is it needed, and does its licence fit? MIT, Apache 2.0, BSD and similar do, GPL does not.
- Are texts short and plain?
- Was it tried on a real PC, and does `docs/testing.md` say so?

## Signing

The setup is not signed, so Windows shows "Unknown Publisher". The owner does not want to pay for a certificate. What was found on 2 January 2027:

| Way | Cost | Publisher | To know |
|---|---|---|---|
| [Microsoft Store](https://storedeveloper.microsoft.com) as an MSIX package | Free, also the account for individuals | The account is in the owner's own name | Not possible with all of netlane, see below |
| [SignPath Foundation](https://signpath.org/terms) | Free | "SignPath Foundation" | They decide whom they accept, and want a project with some reputation, a page about signing, and builds that can be verified |
| [Certum for open source](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | From 49 EUR | "Open Source Developer" and the owner's name | Needs an ID, a utility bill, and a public project that names its author |

Microsoft Artifact Signing is only for individuals in the USA and Canada.

**Microsoft Store:** [Microsoft says](https://learn.microsoft.com/en-us/windows/msix/desktop/desktop-to-uwp-prepare) that "apps that require elevation for any part of their functionality won't be accepted into the Store". An exception is meant for partners and large organisations. netlane needs administrator rights for network priority, upload limits, answers without delay, and the power limit. A Store edition would have to leave them out, start with Windows in another way, be updated by the Store, and have a page about privacy. The setup on GitHub would stay unsigned.

**winget:** the [package manager of Windows](https://learn.microsoft.com/en-us/windows/package-manager/package/repository) is free and does not mention signatures as a condition. Programs from there usually start without the blue warning, because they are not downloaded with a browser. That still has to be tried with netlane. The setup already does what winget asks for: it installs and uninstalls without questions, and comes from the page of the project. A package is a pull request to `microsoft/winget-pkgs`, which Microsoft checks.

## Publish a version

1. Raise the version in `Cargo.toml`, let the owner try the setup, and merge.
2. On Linux, run `tools/package-windows.sh` and `tools/package-linux.sh`.
3. Create a release with the tag `vX.Y.Z`. Upload `netlane-setup-x64.exe`, `netlane-windows-x64.zip` and `netlane-linux-x64.tar.gz`. Installed copies look for exactly the first name, so do not upload it only as a zip.
4. Changed `TERMS.txt`? Then raise its version, and `TERMS_VERSION` in `src/about.rs` and `tools/installer.nsi`, or people who update do not see it. A test compares the three.
5. Are there newer versions of scrcpy, UxPlay or its libraries? Security fixes only reach people with a new version of netlane. Change the numbers, checksums and lists of parts, see `tools/get-scrcpy.sh` and `tools/get-uxplay.sh`.
6. Compare the checksums on the release page with those that the two scripts printed. Give the owner only one package per version, and say so when an older one must not be used.

## Hand a version in to winget

After the release is published:

1. Run `tools/winget.py`. It downloads the public setup and writes four files into `target/winget/manifests/a/ArifFebriana/Netlane/X.Y.Z`.
2. Try them on Windows, without an installed netlane. The first line needs PowerShell as administrator, the others a normal one:

   ```
   winget settings --enable LocalManifestFiles
   winget validate --manifest <folder>
   winget install --manifest <folder>
   winget uninstall netlane
   ```

   If winget does not know the format of the files, update "App Installer" from the Microsoft Store.
3. Hand them in with [Winget-Create](https://github.com/microsoft/winget-create). It signs in to GitHub and opens a public pull request to `microsoft/winget-pkgs`, so only the owner runs it:

   ```
   winget install --id Microsoft.WingetCreate --exact
   wingetcreate submit --prtitle "New package: ArifFebriana.Netlane version X.Y.Z" <folder>
   wingetcreate token --clear
   ```

   Open a new terminal after the first line, or it does not find the command. The download "self-contained" that Microsoft offers as well is from 2022 and too old. The request exists only once a link to it appears.

   For later versions, the title begins with "New version". One version per pull request.
4. The first time, a bot of Microsoft asks for its Contributor License Agreement. The owner has to read and accept it personally.

winget installs without a window. So it shows no terms, and "Start with Windows" is on, as the setup suggests it. Both can be seen in netlane, under "About" and "Optimize".
