# Spec Delta

## Purpose

Defines what the GitHub workflow publishes for a push to main and for a version tag, so that people and Botcito can find, name and verify each build.

## ADDED Requirements

### Requirement: Main build with a fixed name
A push to main SHALL publish the installer as `botcito-setup-latest.exe` in the `alpha` prerelease, replacing the previous one, with the title `Botcito <version> (main)`. The installer and the program inside it SHALL carry the version computed from the git tags (`<next>-alpha.0.<height>` or `<minimum>-alpha.0.<commits>`). The `alpha` release SHALL never be marked as the latest release.

#### Scenario: Push to main
- **WHEN** main is pushed and its version is `0.1.0-alpha.0.108`
- **THEN** the `alpha` prerelease has `botcito-setup-latest.exe`, whose installer title and file properties say 0.1.0-alpha.0.108, and the installed Botcito shows that version in About and in Updates

#### Scenario: Stable link
- **WHEN** main is pushed twice
- **THEN** `https://github.com/ejmarino/botcito/releases/download/alpha/botcito-setup-latest.exe` downloads the second build

### Requirement: Release per version tag
A version tag (`1.2.3`, `v1.2.3`) SHALL publish a release named after the tag with `botcito-setup-<version>.exe`, marked as the latest release. A tag whose version has a `-` part SHALL be published as a prerelease.

#### Scenario: Stable tag
- **WHEN** the tag `v1.2.3` is pushed
- **THEN** a release `v1.2.3` titled "Botcito 1.2.3" has `botcito-setup-1.2.3.exe` and is the latest release

#### Scenario: Release candidate
- **WHEN** the tag `1.3.0-rc.1` is pushed
- **THEN** its release is a prerelease and the latest release does not change

### Requirement: Details file
Every main build and every release SHALL include `botcito-update.json` with the schema number, version, channel (`main` or `release`), tag, commit, commit date, and the installer's file name, size in bytes and SHA-256. It SHALL contain no URLs. The SHA-256 SHALL also be written in the release notes.

#### Scenario: Details match the installer
- **WHEN** a release is published
- **THEN** the size and SHA-256 in its `botcito-update.json` equal those of its installer

#### Scenario: Same commit built again
- **WHEN** the workflow runs again for the same main commit
- **THEN** the version, commit and date in the details file are the same as before

### Requirement: No secrets and no extra permissions
The workflow SHALL use only the token GitHub gives each run, with permission to write contents, and SHALL NOT need any secret.

#### Scenario: Fork or new clone
- **WHEN** the workflow is read
- **THEN** it references no secret other than `github.token`
