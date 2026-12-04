# Code signing policy

Cinetake's Windows releases are built from this repository's source by the
GitHub Actions release workflow (`.github/workflows/release.yml`). Only artifacts
of that workflow are published.

## Status

Current releases are **not code-signed**. The project has applied for free code
signing through the SignPath Foundation. Once the application is accepted, this
section will read:

> Free code signing provided by [SignPath.io](https://about.signpath.io),
> certificate by [SignPath Foundation](https://signpath.org).

## What is signed

Signing covers the binaries built from this repository: `cinetake.exe`,
`cinetake-cli.exe`, the speech helpers (`ct-speech*.exe`) and the installer
(`Cinetake-<version>-windows-x64-setup.exe`). Bundled third-party open-source
binaries, such as the FFmpeg libraries, are included as published upstream and
are not signed by this project.

## Team roles

- **Committers and reviewers:** members of the Cinetake GitHub organization.
- **Approvers:** owners of the Cinetake GitHub organization. Every signing request
  is approved manually for a release built by the release workflow.

All members use multi-factor authentication for GitHub and SignPath.

## Privacy

Cinetake does not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it.
Network access happens only for the optional download of caption models from
Hugging Face, started by the user in the caption setup, and for the update check,
which the user starts from the Help menu or turns on in the preferences (off by
default). The update check fetches a version file and sends no personal data.

## Reporting

Report a suspected compromised or misused signature through a GitHub issue marked
"security", or privately through the repository's security advisory form.
