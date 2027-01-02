# Security policy

Report vulnerabilities in the current release candidate, latest stable release or main branch. Include the affected version, operating system, impact and minimal reproduction with synthetic data. Identify older affected versions if known. Maintenance of older branches is not guaranteed.

## Reporting privately

Private vulnerability reporting is enabled. Do not post a vulnerability in Issues. Use **Report a vulnerability** on the [repository security page](https://github.com/rafaelvitoadrian/voad/security) when available. If the button is missing, request a private contact from [the maintainer](https://github.com/rafaelvitoadrian) through a private contact method on their profile. If none is available, open a blank-detail [contact request](https://github.com/rafaelvitoadrian/voad/issues/new?template=04-contact.yml) with only the words “Please provide a private contact channel.” Wait for a verified maintainer to arrange a private exchange.

Never post vulnerability details, exploit samples, passwords, wallet files, TNS configuration, unredacted logs, SQL history or connection profiles in public issues or pull requests. Do not include live credentials even in a private report. Revoke any accidentally exposed credential immediately.

Maintainers should acknowledge privately, reproduce on an isolated fixture, agree on a fix and disclosure plan, and publish affected versions and remediation when the fix is available. Avoid public reproduction steps before coordinated disclosure.

## Suspected malware or a download mismatch

Do not run a flagged download. Keep real-time protection enabled. Compare the file with the matching release manifest and [scan evidence](https://github.com/rafaelvitoadrian/voad/actions/workflows/antivirus.yml). Report the official download URL, version, filename, SHA-256, scanner, definition version and detection name privately. Do not send the executable, a quarantine archive or any personal files in a public issue. A self-signed publisher warning is distinct from a malware detection. Verify both before use.
