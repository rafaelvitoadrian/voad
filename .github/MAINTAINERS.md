# Maintaining VOAD

## Triage

1. Review the [needs triage queue](https://github.com/rafaelvitoadrian/voad/issues?q=is%3Aissue+is%3Aopen+label%3A%22needs+triage%22). Check for credentials and private data before quoting a report. Redact exposures in the issue and its edit history, notify the reporter to revoke secrets and use the security policy.
2. Identify affected versions, OS, installation mode and data source. Ask for a small synthetic reproduction. Prioritize potential data loss, unintended writes and login failures. If the report duplicates an existing issue, link the original before closing.
3. Confirm the issue type, document reproduction or missing information, and remove **needs triage**. Add **good first issue** only when scope and acceptance criteria are clear. Use **help wanted** for larger tasks.
4. Link the PR to the issue. Review failure paths, storage compatibility, licenses and test evidence. Never run untrusted contributions with signing secrets or a privileged database. Require passing checks appropriate to the change.
5. Close with the fix commit, verification steps and release containing the change, or explain why the issue will not be addressed.

## Repository and release checklist

- Verify Issues and private vulnerability reporting under Settings → Security → Advanced Security. Confirm the private button is visible before advertising it. Maintain a verified private contact route.
- Review branch rules for main, status checks, GitHub Actions permissions and approved maintainers. Keep release credentials unavailable to pull requests. Review workflow edits before merge.
- Check third-party licenses, included fonts, dependency notices, original artwork, sample data and screenshots. Inspect old tags, releases and attachments separately from the current checkout.
- For a release, align Cargo.toml, Cargo.lock, README, manifest and Windows resources. Run Linux, Windows and applicable isolated Oracle tests. Tag a reviewed commit with its new version. Verify checksums, certificate, timestamp, installer and portable packages after publishing. Never reuse a tag for changed files.

## Package verification

Read the [stable release checklist](../docs/stable.md). Rehearse Release manually on a development branch with a temporary self-signed certificate. A manual run on main can use configured signing credentials. Neither publishes. Only a version-tag push publishes a release. Verify both the tag and Cargo version before pushing.

- The [scan script](../scripts/scan-release.sh) checks the exact manifest, expected files, database freshness and a clean result per asset. Run `bash scripts/test-scan-release.sh` to test its failure paths with simulated scanner output.
- Publication requires a successful signature database update, matching checksums and successful ClamAV and Microsoft Defender scans. Windows also checks the portable EXE, ZIP and both Authenticode signatures. Stable tags require trusted, timestamped signatures. The single v1.4.57 exception permits a self-signed build when no production certificate is configured, with certificate matching, timestamp validation and explicit disclosure in the release notes. Tags matching vX.Y.Z-rc.N with corresponding docs/vX.Y.Z-rc.N.md notes use temporary signing without production credentials. Both EXEs must match the package certificate and have timestamps. These builds are published as prereleases only, with latest disabled. Inspect the run summary. The antivirus.txt and defender.txt reports are generated after scanning and sit outside the package manifest.
- [Antivirus](https://github.com/rafaelvitoadrian/voad/actions/workflows/antivirus.yml) rechecks the latest public release each Monday and on manual dispatch. Investigate failures before recommending downloads. Preserve the affected digest and report, pause distribution if needed, and follow the [security policy](../SECURITY.md).
- Confirm a new download on a separate Windows machine with updated Defender. Record the engine, definition date, SHA-256, Authenticode status and findings. Never advertise a guarantee that software is free of malware.

## Repeating the P0 checks

- Run **Oracle XE P0** on a disposable hosted runner. It creates an isolated database with synthetic users. Never point the tests at a shared service.
- Run **Windows UI regression** without inputs for native tests. For package tests, use the Release run ID and the SHA-256 of SHA256SUMS.txt in its ClamAV report. Check both scanner jobs first. The package tests install and remove software and create a temporary standard user on a disposable Windows VM.
- Test SmartScreen separately on a clean Windows client with default protections. Download the final installer and portable EXE through a browser. Record their hashes, Windows version, publisher, warnings and elevation prompts. Stop if blocked. Never bypass protection or manually trust the test certificate.
