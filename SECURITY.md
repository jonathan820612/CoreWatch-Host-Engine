# Security

## Report a vulnerability

Use [GitHub's private vulnerability reporting form](https://github.com/jonathan820612/CoreWatch-Host-Engine/security/advisories/new). Include the RustCoreWatch version, Windows version, affected feature, expected impact, and steps to reproduce privately. Redact credentials, tokens, and personal data from logs and screenshots.

## Verify a download

Use the [README verification steps](README.md#security-windows-smartscreen--verification) to compare your download with the SHA-256 checksum from its release and check the installer signature. The [Windows checks workflow](https://github.com/jonathan820612/CoreWatch-Host-Engine/actions/workflows/windows.yml) publishes desktop test and JavaScript syntax check results. For security fixes, see [GitHub Security Advisories](https://github.com/jonathan820612/CoreWatch-Host-Engine/security/advisories).

## Release security review

- The [RustSec workflow](https://github.com/jonathan820612/CoreWatch-Host-Engine/actions/workflows/rustsec.yml) checks `Cargo.lock` on pull requests, pushes to `main`, and weekly. For new releases it scans the tagged commit and attaches `RustSec-audit.md` with the date, findings, and exceptions. The automated check applies no exceptions. Document any decision to ship with a finding in the release notes, including the advisory ID, rationale, and review date.
- Prioritize the updater, Tauri command permissions, plugin execution, optional elevated helpers and drivers, and the fleet agent's network access for code review. Test standard-user and elevated setup, updates, and uninstall in a clean Windows VM. Record the Windows versions and options used.
- Authenticode-sign and timestamp the installer and first-party executables. Verify the publisher and signatures after packaging and publish SHA-256 checksums for the final assets. Link any malware scan results by the exact artifact hash.
- When releases are built in GitHub Actions, publish an [artifact attestation](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations) for the final downloads and attach an SPDX software bill of materials that includes bundled components.
- For an independent review, publish the reviewed commit, scope, date, and remediation status on GitHub after coordinating disclosure of any vulnerabilities.
