# BitChord Security & Static Audit Report

## 1. Cargo Audit (Desktop Workspace)
```text
cargo :     Fetching advisory database from `https://github.com/RustSec/advisory-db.git`
At line:6 char:4
+   (cargo audit 2>&1 | Out-String).TrimEnd()
+    ~~~~~~~~~~~~~~~~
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
```

## 2. Cargo Audit (Relay Server)
```text
cargo :     Fetching advisory database from `https://github.com/RustSec/advisory-db.git`
At line:11 char:4
+   (cargo audit --file relay-server/Cargo.lock 2>&1 | Out-String).Trim ...
+    ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (    Fetching ad...dvisory-db.git`:String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError
 
      Loaded 1641 security advisories (from C:\Users\alfat\.cargo\advisory-db)
    Updating crates.io index
    Scanning relay-server/Cargo.lock for vulnerabilities (90 crate dependencies)
```

## 3. Cargo Clippy (Workspace Static Analysis)
```text
cargo :    Compiling bitchord-core v0.1.0 (E:\Coding\Bitcord-Rust\crates\bitchord-core)
At line:16 char:4
+   (cargo clippy --workspace --all-targets -- -W clippy::all 2>&1 | Ou ...
+    ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
    + CategoryInfo          : NotSpecified: (   Compiling bi...\bitchord-core):String) [], RemoteException
    + FullyQualifiedErrorId : NativeCommandError
 
   Compiling bitchord-desktop v0.1.0 (E:\Coding\Bitcord-Rust\src-tauri)
warning: using `contains()` instead of `iter().any()` is more efficient
   --> crates\bitchord-core\src\addons\matcher.rs:153:8
    |
153 |     if NEUTRAL_LABELS.iter().any(|&lbl| trimmed == lbl) {
    |        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ help: try: `NEUTRAL_LABELS.contains(&trimmed)`
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#manual_contains
    = note: `-W clippy::manual-contains` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::manual_contains)]`

warning: used consecutive `str::replace` call
   --> crates\bitchord-core\src\addons\matcher.rs:295:10
    |
295 |           .replace(';', ",")
    |  __________^
296 | |         .replace('/', ",");
    | |__________________________^ help: replace with: `replace([';', '/'], ",")`
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_str_replace
    = note: `-W clippy::collapsible-str-replace` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::collapsible_str_replace)]`

warning: this `if` statement can be collapsed
   --> crates\bitchord-core\src\addons\matcher.rs:355:5
    |
355 | /     if target.core.len() > 3 && cand.core.len() > 3 {
356 | |         if target.core.contains(&cand.core) || cand.core.contains(&target.core) {
357 | |             return true;
358 | |         }
359 | |     }
    | |_____^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#collapsible_if
    = note: `-W clippy::collapsible-if` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::collapsible_if)]`
help: collapse nested if block
    |
355 ~     if target.core.len() > 3 && cand.core.len() > 3
356 ~         && (target.core.contains(&cand.core) || cand.core.contains(&target.core)) {
357 |             return true;
358 ~         }
    |

warning: large size difference between variants
   --> crates\bitchord-core\src\addons\resolver.rs:316:1
    |
316 | / pub enum AddonLookupOutcome {
317 | |     /// Resolved a playable add-on stream.
318 | |     Resolved(ResolvedSource),
    | |     ------------------------ the largest variant contains at least 488 bytes
319 | |     /// Lookup was skipped (mode is not `BeforePlay`, or no eligible enabled add-ons exist).
...   |
325 | |     AddonNetworkFailed { message: String },
    | |     -------------------------------------- the second-largest variant contains at least 24 bytes
326 | | }
    | |_^ the entire enum is at least 488 bytes
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#large_enum_variant
    = note: `-W clippy::large-enum-variant` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::large_enum_variant)]`
help: consider boxing the large fields or introducing indirection in some other way to reduce the total size of the 
enum
    |
318 -     Resolved(ResolvedSource),
318 +     Resolved(Box<ResolvedSource>),
    |

warning: large size difference between variants
   --> crates\bitchord-core\src\addons\resolver.rs:331:1
    |
331 | /  pub enum ResolvedSource {
332 | |/     Addon {
333 | ||         addon_id: String,
334 | ||         addon_name: String,
335 | ||         matched_track: AddonTrack,
...   ||
339 | ||         headers: HashMap<String, String>,
340 | ||     },
    | ||_____- the largest variant contains at least 481 bytes
341 | |      InnerTube(ResolvedInnerTubeStream),
    | |      ---------------------------------- the second-largest variant contains at least 192 bytes
342 | |  }
    | |__^ the entire enum is at least 488 bytes
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#large_enum_variant
help: consider boxing the large fields or introducing indirection in some other way to reduce the total size of the 
enum
    |
335 -         matched_track: AddonTrack,
335 +         matched_track: Box<AddonTrack>,
    |

warning: current MSRV (Minimum Supported Rust Version) is `1.80.0` but this item is stable since `1.82.0`
   --> crates\bitchord-core\src\addons\resolver.rs:638:40
    |
638 |                 if best_match.as_ref().is_none_or(|(_, s)| score > *s) {
    |                                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#incompatible_msrv
    = note: `-W clippy::incompatible-msrv` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::incompatible_msrv)]`

warning: very complex type used. Consider factoring parts into `type` definitions
   --> crates\bitchord-core\src\audio\mod.rs:145:21
    |
145 |     event_callback: Arc<RwLock<Option<Arc<dyn Fn(AudioPipelineEvent) + Send + Sync>>>>,
    |                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#type_complexity
    = note: `-W clippy::type-complexity` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::type_complexity)]`

warning: very complex type used. Consider factoring parts into `type` definitions
   --> crates\bitchord-core\src\audio\mod.rs:157:21
    |
157 |     event_callback: Arc<RwLock<Option<Arc<dyn Fn(AudioPipelineEvent) + Send + Sync>>>>,
    |                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#type_complexity

warning: very complex type used. Consider factoring parts into `type` definitions
   --> crates\bitchord-core\src\audio\mod.rs:777:15
    |
777 |     event_cb: Arc<RwLock<Option<Arc<dyn Fn(AudioPipelineEvent) + Send + Sync>>>>,
    |               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#type_complexity

warning: called `unwrap` on `standby_deck` after checking its variant with `is_some`
    --> crates\bitchord-core\src\audio\mod.rs:1236:30
     |
1235 |                 let to_push: &[f32] = if crossfade_active && standby_deck.is_some() {
     |                                                              ---------------------- the check is happening here
1236 |                     let sb = standby_deck.as_mut().unwrap();
     |                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
     |
     = help: try using `match`
     = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#unnecessary_unwrap
     = note: `-W clippy::unnecessary-unwrap` implied by `-W clippy::all`
     = help: to override `-W clippy::all` add `#[allow(clippy::unnecessary_unwrap)]`

warning: large size difference between variants
   --> crates\bitchord-core\src\discord\mod.rs:188:1
    |
188 | /  enum DiscordCommand {
189 | |/     UpdatePlayback {
190 | ||         state: PlaybackState,
191 | ||         force: bool,
192 | ||     },
    | ||_____- the largest variant contains at least 345 bytes
193 | |      UpdateSettings(DiscordRpcSettings),
    | |      ---------------------------------- the second-largest variant contains at least 32 bytes
194 | |      Clear,
195 | |      Shutdown(Option<Sender<()>>),
196 | |  }
    | |__^ the entire enum is at least 352 bytes
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#large_enum_variant
help: consider boxing the large fields or introducing indirection in some other way to reduce the total size of the 
enum
    |
190 -         state: PlaybackState,
190 +         state: Box<PlaybackState>,
    |

warning: this OR pattern can be rewritten using a range
   --> crates\bitchord-core\src\innertube\stream.rs:845:31
    |
845 |             || matches!(itag, 141 | 140 | 139)
    |                               ^^^^^^^^^^^^^^^ help: try: `139..=141`
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#manual_range_patterns
    = note: `-W clippy::manual-range-patterns` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::manual_range_patterns)]`

warning: this `if` guard returns a bool literal and is followed by another
   --> crates\bitchord-core\src\lyrics\mod.rs:160:5
    |
160 | /     if dur_secs >= 90
161 | |         && dur_secs.saturating_sub(last_secs) > 75
162 | |         && (last_secs as f64) < (dur_secs as f64 * 0.80)
...   |
166 | |     true
    | |________^
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_bool
    = note: `-W clippy::needless-bool` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::needless_bool)]`
help: you can reduce it to
    |
160 ~     !(dur_secs >= 90
161 +         && dur_secs.saturating_sub(last_secs) > 75 && (last_secs as f64) < (dur_secs as f64 * 0.80))
    |

warning: accessing first element with `self.tracks.get(0)`
   --> crates\bitchord-core\src\models.rs:353:13
    |
353 |             self.tracks.get(0)
    |             ^^^^^^^^^^^^^^^^^^ help: try: `self.tracks.first()`
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#get_first
    = note: `-W clippy::get-first` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::get_first)]`

warning: the loop variable `i` is only used to index `self.tracks`
   --> crates\bitchord-core\src\models.rs:378:30
    |
378 |                     for i in 0..=cur {
    |                              ^^^^^^^
    |
note: for this index operation
   --> crates\bitchord-core\src\models.rs:379:38
    |
379 |                         rebuilt.push(self.tracks[i].clone());
    |                                      ^^^^^^^^^^^^^^
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_range_loop
    = note: `-W clippy::needless-range-loop` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::needless_range_loop)]`
help: consider using an iterator
    |
378 -                     for i in 0..=cur {
378 +                     for <item> in self.tracks.iter().take(cur + 1) {
    |

warning: the loop variable `i` is only used to index `self.tracks`
   --> crates\bitchord-core\src\models.rs:381:30
    |
381 |                     for i in (cur + 1)..target_index {
    |                              ^^^^^^^^^^^^^^^^^^^^^^^
    |
note: for this index operation
   --> crates\bitchord-core\src\models.rs:383:42
    |
383 | ...                   rebuilt.push(self.tracks[i].clone());
    |                                    ^^^^^^^^^^^^^^
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_range_loop
help: consider using an iterator
    |
381 -                     for i in (cur + 1)..target_index {
381 +                     for <item> in self.tracks.iter().take(target_index).skip((cur + 1)) {
    |

warning: the loop variable `i` is only used to index `self.tracks`
   --> crates\bitchord-core\src\models.rs:391:30
    |
391 |                     for i in (target_index + 1)..self.tracks.len() {
    |                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
note: for this index operation
   --> crates\bitchord-core\src\models.rs:393:42
    |
393 | ...                   rebuilt.push(self.tracks[i].clone());
    |                                    ^^^^^^^^^^^^^^
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_range_loop
help: consider using an iterator
    |
391 -                     for i in (target_index + 1)..self.tracks.len() {
391 +                     for <item> in self.tracks.iter().take(self.tracks.len()).skip((target_index + 1)) {
    |

warning: the loop variable `i` is only used to index `self.tracks`
   --> crates\bitchord-core\src\models.rs:396:30
    |
396 |                     for i in (target_index + 1)..self.tracks.len() {
    |                              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
note: for this index operation
   --> crates\bitchord-core\src\models.rs:398:42
    |
398 | ...                   rebuilt.push(self.tracks[i].clone());
    |                                    ^^^^^^^^^^^^^^
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_range_loop
help: consider using an iterator
    |
396 -                     for i in (target_index + 1)..self.tracks.len() {
396 +                     for <item> in self.tracks.iter().take(self.tracks.len()).skip((target_index + 1)) {
    |

warning: the loop variable `i` is only used to index `self.tracks`
   --> crates\bitchord-core\src\models.rs:408:26
    |
408 |                 for i in 0..=cur {
    |                          ^^^^^^^
    |
note: for this index operation
   --> crates\bitchord-core\src\models.rs:409:34
    |
409 |                     rebuilt.push(self.tracks[i].clone());
    |                                  ^^^^^^^^^^^^^^
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_range_loop
help: consider using an iterator
    |
408 -                 for i in 0..=cur {
408 +                 for <item> in self.tracks.iter().take(cur + 1) {
    |

warning: current MSRV (Minimum Supported Rust Version) is `1.80.0` but this item is stable since `1.82.0`
  --> crates\bitchord-core\src\spotify\api.rs:65:26
   |
65 |         if best.as_ref().is_none_or(|(best_w, _)| width > *best_w) {
   |                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#incompatible_msrv

warning: current MSRV (Minimum Supported Rust Version) is `1.80.0` but this item is stable since `1.82.0`
  --> crates\bitchord-core\src\spotify\api.rs:91:26
   |
91 |         if best.as_ref().is_none_or(|(best_w, _)| width >= *best_w) {
   |                          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#incompatible_msrv

warning: called `Iterator::last` on a `DoubleEndedIterator`; this will needlessly iterate the entire iterator
   --> crates\bitchord-core\src\spotify\api.rs:489:17
    |
489 | /                 sources
490 | |                     .iter()
491 | |                     .filter_map(|s| s.get("url").and_then(Value::as_str))
492 | |                     .last()
    | |___________________________^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#double_ended_iterator_last
    = note: `-W clippy::double-ended-iterator-last` implied by `-W clippy::all`
    = help: to override `-W clippy::all` add `#[allow(clippy::double_ended_iterator_last)]`
help: try
    |
492 -                     .last()
492 +                     .next_back()
    |

warning: called `Iterator::last` on a `DoubleEndedIterator`; this will needlessly iterate the entire iterator
   --> crates\bitchord-core\src\spotify\api.rs:590:17
    |
590 | /                 sources
591 | |                     .iter()
592 | |                     .filter_map(|s| s.get("url").and_then(Value::as_str))
593 | |                     .last()
    | |___________________________^
    |
    = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#double_ended_iterator_last
help: try
    |
593 -                     .last()
593 +                     .next_back()
    |

warning: this `if` guard returns a bool literal and is followed by another
   --> crates\bitchord-core\src\spotify\sync.rs:148:5
    |
148 | /     if shorter_char_len >= 4 && shorter.iter().all(|w| longer.contains(w)) {
149 | |         return true;
150 | |     }
151 | |     false
    | |_________^ help: you can reduce it to: `shorter_char_len >= 4 && shorter.iter().all(|w| longer.contains(w))`
    |
    = help: for further information visit https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#needless_bool

warning: `bitchord-core` (lib) generated 24 warnings (run `cargo clippy --fix --lib -p bitchord-core -- -W 
clippy::all` to apply 9 suggestions)
    Checking bitchord-cli v0.1.0 (E:\Coding\Bitcord-Rust\crates\bitchord-cli)
warning: unnecessary use of `clone` to create a slice from a reference
    --> crates\bitchord-core\src\storage\mod.rs:3126:17
     |
3126 |                 &[t1.clone()],
     |                 ^^^^^^^^^^^^^ help: try: `std::slice::from_ref(&t1)`
     |
     = help: for further information visit 
https://rust-lang.github.io/rust-clippy/rust-1.100.0/index.html#cloned_ref_to_slice_refs
     = note: `-W clippy::cloned-ref-to-slice-refs` implied by `-W clippy::all`
     = help: to override `-W clippy::all` add `#[allow(clippy::cloned_ref_to_slice_refs)]`

warning: `bitchord-core` (lib test) generated 25 warnings (24 duplicates) (run `cargo clippy --fix --lib -p 
bitchord-core --tests -- -W clippy::all` to apply 1 suggestion)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.72s
```

## 4. NPM Audit (Frontend UI)
```text
found 0 vulnerabilities
```
