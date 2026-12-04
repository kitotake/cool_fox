# Security policy

## Scope and threat model

The loader maps and executes title binaries as native code in the current
process. They inherit the user's permissions to access files, devices, and
network resources. **cool_fox does not sandbox or isolate the title.** The
runtime's import policy and `--strict` option are not security boundaries.
Treat an untrusted or modified title binary like any other untrusted
executable.

The project aims to protect the integrity of its own source tree and launcher
and to handle malformed title data without memory-safety bugs or uncontrolled
panics. These goals do not make execution of title code safe. Do not run
unknown binaries, and do not send title files, assets, captures, shader dumps,
or other derived data in a security report.

## Reporting a vulnerability

Please do not report an exploitable issue in a public issue or pull request.
Use GitHub's private vulnerability reporting for this repository if it is
available. If it is not enabled, contact the maintainers through a private
contact method linked from the repository and request a secure reporting
channel before sharing technical details.

Include the affected commit or release, the impact, and a minimal
reproduction using synthetic data where possible. Do not attach game files or
data derived from them. The maintainers aim to acknowledge reports within
seven days; this is a target, not a guarantee.

## Supported versions

There is no declared stable release or security-support window. Reports
against the current `main` branch are preferred. Older snapshots may not
receive fixes.
