# Spec Delta

## Purpose

Defines how the details file of every published build is signed with Ed25519, which keys are trusted, how they are created, kept, rotated and retired, and how the signing secret is protected on GitHub.

## ADDED Requirements

### Requirement: Every published details file is signed
Every main build and every release SHALL publish `botcito-update.json.sig` next to `botcito-update.json`. It SHALL contain one or more minisign Ed25519 signatures of the exact bytes of `botcito-update.json`, each made with a key whose public key is in `keys/update-keys.pub` at the published commit. The details file SHALL keep schema 1 and its fields, so that versions without signature checking still read it.

#### Scenario: Main push
- **WHEN** main is pushed
- **THEN** the `alpha` prerelease has `botcito-setup-latest.exe`, `botcito-update.json` and `botcito-update.json.sig`, and `cargo xtask verify` accepts the signature of that details file

#### Scenario: Release tag
- **WHEN** the tag `v1.2.3` is pushed
- **THEN** the release `v1.2.3` has `botcito-setup-1.2.3.exe`, `botcito-update.json` and `botcito-update.json.sig`

#### Scenario: Old reader
- **WHEN** Botcito 0.1.1 reads a signed release's `botcito-update.json`
- **THEN** it parses it as before and ignores the signature file

### Requirement: Sign only what matches
The signing step SHALL recompute the installer's size and SHA-256 and SHALL refuse to sign, failing the workflow, when they differ from the details file, when the details file is not valid by the rules Botcito applies, or when the channel and tag do not agree (`main` only with tag `alpha`; `release` only with another tag and a version without a pre-release part, or a pre-release version for a prerelease tag). After signing it SHALL verify the signature with the public keys in the repository and fail if no key accepts it.

#### Scenario: Installer changed after the details were written
- **WHEN** the installer given to the signing step differs from the size or SHA-256 in the details file
- **THEN** nothing is signed and nothing is published

#### Scenario: Secret that is not in the key list
- **WHEN** the secret holds a private key whose public key is not in `keys/update-keys.pub`
- **THEN** signing fails before anything is published

### Requirement: Trusted keys compiled into the program
The program SHALL trust exactly the public keys in `keys/update-keys.pub`, compiled into it. Release builds SHALL fail to compile when the file holds no valid key, unless the builder explicitly allows a build without keys (which then verifies, and installs, nothing), and SHALL always fail when the file holds a key marked as a test key. No setting, file or variable SHALL add a key in release builds; debug builds MAY trust one extra test key from an environment variable, for testing with fake releases.

#### Scenario: Release build without keys
- **WHEN** a release build is made with an empty or malformed `keys/update-keys.pub`
- **THEN** the build fails with a message that names the file

#### Scenario: Test key left in the file
- **WHEN** `keys/update-keys.pub` holds a key marked `test` and a release build is made
- **THEN** the build fails and names the key

#### Scenario: Test key variable in a release build
- **WHEN** the debug-only test key variable is set for a release build
- **THEN** the release build ignores it

### Requirement: Private keys never in the repository
`cargo xtask keygen` SHALL write the new private key only to a path outside the repository's working tree (the signing key without a password, the recovery key protected with a password asked twice), and SHALL print the public key line to add to `keys/update-keys.pub`. It SHALL refuse a path inside the working tree and SHALL NOT overwrite an existing file. `cargo xtask sign` SHALL read the private key only from an environment variable or a file outside the working tree. Tests SHALL use throwaway keys created in temporary folders.

#### Scenario: Key path inside the repository
- **WHEN** the owner runs `cargo xtask keygen --out .\botcito.key` from the repository
- **THEN** it refuses and writes nothing

#### Scenario: New key
- **WHEN** the owner runs `cargo xtask keygen --role signing --out D:\keys\botcito-signing-2027.key`
- **THEN** that file holds the private key and the console shows the public key line with its key id, and nothing changes in the repository

### Requirement: Signing secret in a protected environment
The private signing key SHALL be the only secret of the GitHub environment `update-signing`, whose deployment rules allow only the `main` branch and tags matching `v*`. Only the publishing job SHALL use that environment; the job that builds and tests SHALL have read-only access to contents and no secrets. Pull requests SHALL never reach the publishing job. Only tags matching `v*` SHALL publish a release.

#### Scenario: Pull request
- **WHEN** a pull request runs the workflow
- **THEN** it builds and tests, and no job has the signing secret or write access

#### Scenario: Tag without v
- **WHEN** the tag `1.2.3` is pushed
- **THEN** no release is published and nothing is signed

### Requirement: Key rotation and recovery
`keys/update-keys.pub` SHALL be able to hold several keys, each with a comment saying its role (signing or recovery) and since when. A new key SHALL be introduced by a release that adds it while the old key still signs; during a transition the signature file SHALL be able to carry signatures by both keys; a key SHALL be retired by a release that removes it. An offline recovery key, whose private part is never on GitHub, SHALL be able to sign a release by hand when the signing key is lost or leaked.

#### Scenario: Planned rotation
- **WHEN** a new signing key is added in release N and the workflow signs with both keys until the old one is removed
- **THEN** installs older than N and installs from N on both accept every release published in the transition

#### Scenario: Signing key lost
- **WHEN** the signing key is lost and the recovery key is in the program
- **THEN** the owner signs one release by hand with the recovery key that adds a new signing key, and existing installs update to it without reinstalling
