# Security

## Report a problem in private

Please do not put security problems in a public issue, pull request or discussion.

Use GitHub's private vulnerability reporting:
**[Report a vulnerability](https://github.com/anurag-handique/NearFold/security/advisories/new)**
(also under the repository's **Security** tab). Only the maintainers can read it. You need a GitHub account.

If that page does not offer a report form, open an issue that only asks for a private way to report a security
problem, with no details.

Please include:

- the version or commit, and your operating system;
- the steps to repeat it, with a made-up file if one is needed;
- what someone could gain by it.

Do not send real documents, or logs, file names or paths that you would not want others to see.

This is a small free project, so there is no promised response time and no reward. Please give us a chance to
fix a problem before you publish it.

## What counts

Anything that breaks a promise of the app, for example:

- file names, paths, contents or other details leaving the computer;
- a file being changed, moved or deleted without your approval, or an indexed file being run;
- reaching files outside the folders you chose;
- a crafted document, ZIP file or settings file that runs code, escapes its limits or stops a whole scan;
- the interface gaining access to files, a shell or the network.

The threats we plan for, and the controls against them, are in [docs/THREAT-MODEL.md](docs/THREAT-MODEL.md).

## Known limits

These are known and need no report, though ideas are welcome:

- The programs that read documents run with your own rights. There is no sandbox around them yet.
- The index is not encrypted, and can hold the text of your documents.
- The installer is not signed.

## Which versions get fixes

Nothing has been released yet. Fixes go to the `main` branch.
