# BitChord Security & Static Audit Report

## 1. Cargo Audit (Desktop Workspace)
```text
cargo :     Fetching advisory database from `https://github.com/RustSec/advisory-db.git`
At line:1 char:2
+ (cargo audit 2>&1 | Out-String).TrimEnd() | Out-File -FilePath $repor ...
+  ~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (    Fetching ad...dvisory-db.git`:String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError
 
      Loaded 1641 security advisories (from C:\Users\alfat\.cargo\advisory-db)
    Updating crates.io index
    Scanning Cargo.lock for vulnerabilities (558 crate dependencies)
Crate:     libsqlite3-sys
Version:   0.30.1
Title:     `libsqlite3-sys` via C SQLite CVE-2026-119375
Date:      2026-10-30
ID:        RUSTSEC-2026-0459
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0459
Severity:  6.8 (medium)
Solution:  Upgrade to >=0.39.0 (patched)

Crate:     ringbuf
Version:   0.4.8
Title:     Double free / use-after-free in `Consumer::skip` and `Consumer::clear` when an element's `Drop` panics
Date:      2026-09-21
ID:        RUSTSEC-2026-0293
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0293
Solution:  Upgrade to >=0.5.2 (patched)

Crate:     chrono
Version:   0.4.45
Warning:   unmaintained
Title:     chrono is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0543
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0543
Solution:  No fixed upgrade is available!

error: 2 vulnerabilities found!
warning: 1 allowed warning found
