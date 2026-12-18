use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::oneshot;
use uuid::Uuid;

use bitchord_core::innertube::cipher::{
    is_allowed_player_js_url, patch_player_js_exports_detailed, redact_sensitive_log_str,
};
use bitchord_core::innertube::{
    WebRemixSolveRequest, WebRemixSolveResult, WebRemixSolver, WEB_USER_AGENT,
};
use bitchord_core::{CoreError, CoreResult};

const SOLVER_WINDOW_LABEL: &str = "ytm-web-remix-solver";
const SOLVER_BOOTSTRAP_URL: &str = "https://www.youtube.com/robots.txt";
const SOLVER_RESULT_HOST: &str = "bitchord-solver.invalid";
const SOLVER_ALLOWED_HOSTS: &[&str] = &[
    "www.youtube.com",
    "music.youtube.com",
    "youtube.com",
    "www.gstatic.com",
    "www.google.com",
    "jnn-pa.googleapis.com",
];
const MAX_RESULT_URL_LEN: usize = 256 * 1024;
const PAGE_LOAD_TIMEOUT: Duration = Duration::from_secs(10);
const EVAL_TIMEOUT: Duration = Duration::from_secs(12);
const IDLE_CLOSE_TIMEOUT: Duration = Duration::from_secs(90);

// Public YouTube web client BotGuard protocol constants (not private API credentials).
// These keys are served publicly to every browser visiting youtube.com / music.youtube.com
// and are standard across open-source YouTube clients (e.g., yt-dlp, YouTube.js).
const BOTGUARD_CREATE_URL: &str = "https://www.youtube.com/api/jnn/v1/Create";
const BOTGUARD_GENERATE_IT_URL: &str = "https://www.youtube.com/api/jnn/v1/GenerateIT";
const BOTGUARD_API_KEY: &str = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw";
const BOTGUARD_REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
const INTEGRITY_MARGIN: Duration = Duration::from_secs(600);
const MAX_SOLVER_REDIRECTS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SolverNavAction {
    ResultPayload,
    Allow,
    Block,
}

fn classify_solver_navigation(url: &Url) -> SolverNavAction {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return SolverNavAction::Block;
    }
    let Some(host) = url.host_str() else {
        return SolverNavAction::Block;
    };
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    if normalized == SOLVER_RESULT_HOST {
        return SolverNavAction::ResultPayload;
    }
    if SOLVER_ALLOWED_HOSTS
        .iter()
        .any(|allowed| normalized == *allowed)
    {
        SolverNavAction::Allow
    } else {
        SolverNavAction::Block
    }
}

fn is_allowed_solver_redirect_target(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    url.host_str()
        .is_some_and(|host| SOLVER_ALLOWED_HOSTS.contains(&host))
}

fn solver_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() > MAX_SOLVER_REDIRECTS {
            return attempt.error("too many redirects");
        }
        if is_allowed_solver_redirect_target(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("disallowed solver redirect target")
        }
    })
}

fn parse_result_url(url: &Url) -> Option<(u64, Cow<'_, str>, Cow<'_, str>)> {
    let mut id: Option<u64> = None;
    let mut nonce: Option<Cow<'_, str>> = None;
    let mut payload: Option<Cow<'_, str>> = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "id" => id = v.parse::<u64>().ok(),
            "nonce" => {
                if !v.is_empty() {
                    nonce = Some(v);
                }
            }
            "payload" => {
                if !v.is_empty() {
                    payload = Some(v);
                }
            }
            _ => {}
        }
    }
    Some((id?, nonce?, payload?))
}

fn handle_solver_result_navigation(state: &Mutex<InnerState>, url: &Url) {
    if url.as_str().len() > MAX_RESULT_URL_LEN {
        tracing::warn!("Dropped oversized WebView2 solver result payload");
        return;
    }
    let Some((id, nonce, payload_b64)) = parse_result_url(url) else {
        return;
    };

    // Validate (id, nonce) BEFORE removing the pending entry and BEFORE decoding Base64/JSON.
    let call = {
        let mut st = state.lock().expect("solver state lock poisoned");
        let Some(existing) = st.pending.get(&id) else {
            return;
        };
        if existing.nonce != nonce.as_ref() {
            tracing::warn!(id, "Dropped WebView2 solver payload with mismatched nonce");
            return;
        }
        st.pending.remove(&id)
    };

    let Some(call) = call else {
        return;
    };

    let decoded = base64_decode_lenient(payload_b64.as_ref()).and_then(|bytes| {
        serde_json::from_slice::<Value>(&bytes).map_err(|e| format!("payload json: {e}"))
    });
    let res = match decoded {
        Ok(val) => {
            if val.get("ok").and_then(Value::as_bool) == Some(true) {
                Ok(val.get("value").cloned().unwrap_or(Value::Null))
            } else {
                let raw_err = val
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("solver JS error");
                Err(sanitize_log_str(raw_err, 120))
            }
        }
        Err(e) => Err(e),
    };
    let _ = call.tx.send(res);
}

fn sanitize_log_str(raw: &str, max_chars: usize) -> String {
    redact_sensitive_log_str(raw, max_chars)
}

fn sanitize_log_error(err: &CoreError) -> String {
    sanitize_log_str(&err.to_string(), 200)
}

fn base64_decode_lenient(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' || b == b'.' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err("invalid base64 character".to_string()),
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
fn base64url_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        let triple = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        }
        if i + 2 < bytes.len() {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        }
        i += 3;
    }
    out
}

fn descramble_challenge(scrambled: &str) -> Result<String, String> {
    let bytes = base64_decode_lenient(scrambled)?;
    let unshifted: Vec<u8> = bytes.into_iter().map(|b| b.wrapping_add(97)).collect();
    String::from_utf8(unshifted).map_err(|_| "invalid utf-8 in challenge".to_string())
}

fn first_string_in_array(val: Option<&Value>) -> Value {
    val.and_then(Value::as_array)
        .and_then(|arr| arr.iter().find_map(Value::as_str))
        .map(|s| Value::String(s.to_string()))
        .unwrap_or(Value::Null)
}

fn parse_challenge_data(raw: &str) -> Result<Value, String> {
    let scrambled: Value =
        serde_json::from_str(raw).map_err(|e| format!("challenge json: {e}"))?;
    let arr = scrambled
        .as_array()
        .ok_or_else(|| "challenge root is not array".to_string())?;

    let decoded_storage: Value;
    let challenge_arr = if let Some(s) = arr.get(1).and_then(Value::as_str) {
        let descrambled = descramble_challenge(s)?;
        decoded_storage = serde_json::from_str(&descrambled)
            .map_err(|e| format!("descrambled challenge json: {e}"))?;
        decoded_storage
            .as_array()
            .ok_or_else(|| "descrambled challenge is not array".to_string())?
    } else {
        arr.first()
            .and_then(Value::as_array)
            .ok_or_else(|| "unscrambled challenge is not array".to_string())?
    };

    let message_id = challenge_arr
        .first()
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge messageId".to_string())?;
    let interpreter_hash = challenge_arr
        .get(3)
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge interpreterHash".to_string())?;
    let program = challenge_arr
        .get(4)
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge program".to_string())?;
    let global_name = challenge_arr
        .get(5)
        .and_then(Value::as_str)
        .ok_or_else(|| "missing challenge globalName".to_string())?;
    let client_experiments_state_blob = challenge_arr
        .get(7)
        .and_then(Value::as_str)
        .unwrap_or("");

    Ok(json!({
        "messageId": message_id,
        "interpreterJavascript": {
            "privateDoNotAccessOrElseSafeScriptWrappedValue": first_string_in_array(challenge_arr.get(1)),
            "privateDoNotAccessOrElseTrustedResourceUrlWrappedValue": first_string_in_array(challenge_arr.get(2)),
        },
        "interpreterHash": interpreter_hash,
        "program": program,
        "globalName": global_name,
        "clientExperimentsStateBlob": client_experiments_state_blob,
    }))
}

fn parse_integrity_token_data(raw: &str) -> Result<(Vec<u8>, u64), String> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| format!("integrity token json: {e}"))?;
    let arr = val
        .as_array()
        .ok_or_else(|| "integrity token root is not array".to_string())?;
    let b64 = arr
        .first()
        .and_then(Value::as_str)
        .ok_or_else(|| "missing integrity token bytes".to_string())?;
    let ttl_secs = arr
        .get(1)
        .and_then(Value::as_u64)
        .ok_or_else(|| "missing integrity token ttl".to_string())?;
    let bytes = base64_decode_lenient(b64)?;
    Ok((bytes, ttl_secs))
}

const PO_TOKEN_AND_BRIDGE_JS: &str = r#"(function () {
  if (window.__bc_harness_ready) { return; }

  window.__bc_webPoSignalOutput = null;
  window.__bc_poTokenMinter = null;
  window.__bc_n = null;
  window.__bc_s = null;
  window.__bc_patch_err = null;

  window.__bc_redact = function (e, tok) {
    var m = String(e && e.message ? e.message : e);
    if (tok) { m = m.split(tok).join("[redacted]"); }
    return m
      .replace(/\b(?:https?|wss?):\/\/[^\s"'<>]+/gi, "[redacted]")
      .replace(/\bSAPISIDHASH\s+\S+/gi, "[redacted]")
      .replace(/["']?\b(?:sig|signature|pot|po_?token|key|n|s|sp|cookies?|sapisid|apisid|hsid|ssid|sid|__secure-[13]p(?:apisid|sid[a-z0-9_-]*)|authorization|sapisidhash|visitordata|visitor_data)\b["']?\s*[:=]\s*(?:"[^"]*"|'[^']*'|[^\s,;'"&}\]]+)/gi, "[redacted]")
      .slice(0, 120);
  };

  window.__bc_send = function (id, nonce, obj) {
    try {
      var bytes = new TextEncoder().encode(JSON.stringify(obj));
      var bin = "";
      for (var i = 0; i < bytes.length; i++) {
        bin += String.fromCharCode(bytes[i]);
      }
      var b64 = btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
      window.location.href = "https://bitchord-solver.invalid/result?id=" + id + "&nonce=" + encodeURIComponent(nonce) + "&payload=" + b64;
    } catch (_) {}
  };

  function loadBotGuard(challengeData) {
    var bgVm = window[challengeData.globalName];
    var bgProgram = challengeData.program;
    var bgVmFunctions = null;

    if (!bgVm) throw new Error("[BotGuardClient]: VM not found in the global object");
    if (!bgVm.a) throw new Error("[BotGuardClient]: Could not load program");

    var vmFunctionsCallback = function (
      asyncSnapshotFunction,
      shutdownFunction,
      passEventFunction,
      checkCameraFunction
    ) {
      bgVmFunctions = {
        asyncSnapshotFunction: asyncSnapshotFunction,
        shutdownFunction: shutdownFunction,
        passEventFunction: passEventFunction,
        checkCameraFunction: checkCameraFunction
      };
    };

    bgVm.a(bgProgram, vmFunctionsCallback, true, undefined, function () {}, [[], []]);

    return new Promise(function (resolve, reject) {
      var attempts = 0;
      var maxAttempts = 10000;
      var timer = setInterval(function () {
        if (bgVmFunctions && bgVmFunctions.asyncSnapshotFunction) {
          clearInterval(timer);
          resolve({ vmFunctions: bgVmFunctions, vm: bgVm, program: bgProgram });
        } else if (attempts >= maxAttempts) {
          clearInterval(timer);
          reject(new Error("[BotGuardClient]: Timeout waiting for asyncSnapshotFunction"));
        }
        attempts++;
      }, 1);
    });
  }

  function snapshot(botguard, args) {
    return new Promise(function (resolve, reject) {
      if (!botguard.vmFunctions || !botguard.vmFunctions.asyncSnapshotFunction) {
        return reject(new Error("[BotGuardClient]: Async snapshot function not found"));
      }
      try {
        botguard.vmFunctions.asyncSnapshotFunction(
          function (response) { resolve(response); },
          [args.contentBinding, args.signedTimestamp, args.webPoSignalOutput, args.skipPrivacyBuffer]
        );
      } catch (e) {
        reject(new Error("[BotGuardClient]: Snapshot failed: " + window.__bc_redact(e)));
      }
    });
  }

  window.__bc_runBotGuard = function (challengeData) {
    var interp = challengeData && challengeData.interpreterJavascript
      ? challengeData.interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue
      : null;
    if (interp) {
      (new Function(interp))();
    } else {
      throw new Error("[BotGuardClient]: Could not load VM - no interpreter JavaScript");
    }

    var webPoSignalOutput = [];
    return loadBotGuard({
      globalName: challengeData.globalName,
      program: challengeData.program
    }).then(function (botguard) {
      return snapshot(botguard, { webPoSignalOutput: webPoSignalOutput });
    }).then(function (botguardResponse) {
      window.__bc_webPoSignalOutput = webPoSignalOutput;
      return botguardResponse;
    });
  };

  window.__bc_createPoTokenMinter = async function (integrityBytes) {
    var output = window.__bc_webPoSignalOutput;
    var getMinter = output && output[0];
    if (typeof getMinter !== "function") {
      throw new Error("PMD:Invalid - webPoSignalOutput[0] is not a function");
    }
    var minterResult = getMinter(new Uint8Array(integrityBytes));
    var mintCallback = (minterResult && typeof minterResult.then === "function")
      ? await minterResult
      : minterResult;
    if (typeof mintCallback !== "function") {
      throw new Error("APF:Invalid - mintCallback is not a function");
    }
    window.__bc_poTokenMinter = mintCallback;
  };

  window.__bc_obtainPoToken = async function (identifierBytes) {
    if (!window.__bc_poTokenMinter) {
      throw new Error("MNT:NotInit - poTokenMinter was not initialized");
    }
    var mintResult = window.__bc_poTokenMinter(new Uint8Array(identifierBytes));
    var result = (mintResult && typeof mintResult.then === "function")
      ? await mintResult
      : mintResult;
    if (!(result instanceof Uint8Array)) {
      throw new Error("ODM:Invalid - result is not Uint8Array");
    }
    var bin = "";
    for (var i = 0; i < result.length; i++) {
      bin += String.fromCharCode(result[i]);
    }
    return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_");
  };

  window.__bc_harness_ready = true;
})();"#;

struct PendingCall {
    nonce: String,
    tx: oneshot::Sender<Result<Value, String>>,
}

#[derive(Default)]
struct InnerState {
    pending: HashMap<u64, PendingCall>,
    page_loaded_tx: Option<oneshot::Sender<()>>,
    harness_loaded: bool,
    loaded_player_js_url: Option<String>,
    minter_expires_at: Option<Instant>,
    cached_po_token: Option<(String, String, Instant)>,
}

fn commit_loaded_player_js(
    state: &Mutex<InnerState>,
    generation: &AtomicU64,
    expected_gen: u64,
    player_js_url: String,
) -> CoreResult<()> {
    let mut st = state.lock().expect("solver state lock poisoned");
    if generation.load(Ordering::SeqCst) != expected_gen {
        return Err(CoreError::InnerTube(
            "WebView2 solver aborted due to shutdown".to_string(),
        ));
    }
    st.loaded_player_js_url = Some(player_js_url);
    Ok(())
}

fn commit_minter_expiry(
    state: &Mutex<InnerState>,
    generation: &AtomicU64,
    expected_gen: u64,
    expires_at: Instant,
) -> CoreResult<()> {
    let mut st = state.lock().expect("solver state lock poisoned");
    if generation.load(Ordering::SeqCst) != expected_gen {
        return Err(CoreError::InnerTube(
            "WebView2 solver aborted due to shutdown".to_string(),
        ));
    }
    st.minter_expires_at = Some(expires_at);
    Ok(())
}

fn commit_po_token(
    state: &Mutex<InnerState>,
    generation: &AtomicU64,
    expected_gen: u64,
    session_id: String,
    token: String,
    fallback_ttl: Duration,
) -> CoreResult<()> {
    let mut st = state.lock().expect("solver state lock poisoned");
    if generation.load(Ordering::SeqCst) != expected_gen {
        return Err(CoreError::InnerTube(
            "WebView2 solver aborted due to shutdown".to_string(),
        ));
    }
    let expires_at = st
        .minter_expires_at
        .unwrap_or_else(|| Instant::now() + fallback_ttl);
    st.cached_po_token = Some((session_id, token, expires_at));
    Ok(())
}

/// Lazy, auto-closing hidden WebView2 solver for `WEB_REMIX` Premium playback.
///
/// Zero WebView2 instances are created until an authenticated Premium account actually resolves a
/// `WEB_REMIX` stream (`itag 141` / `774`). After solving, an idle timer destroys the hidden window
/// after 90 seconds of inactivity, and `shutdown()` releases it immediately on logout/quit.
pub struct WebView2RemixSolver {
    app: AppHandle,
    http: reqwest::Client,
    solve_lock: Arc<tokio::sync::Mutex<()>>,
    state: Arc<Mutex<InnerState>>,
    next_req_id: AtomicU64,
    generation: Arc<AtomicU64>,
}

impl WebView2RemixSolver {
    pub fn new(app: AppHandle) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(solver_redirect_policy())
            .build()
            .expect("failed to build WebView2RemixSolver HTTP client");
        Self {
            app,
            http,
            solve_lock: Arc::new(tokio::sync::Mutex::new(())),
            state: Arc::new(Mutex::new(InnerState::default())),
            next_req_id: AtomicU64::new(1),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    fn reset_window_state_without_gen_bump(&self) {
        let mut st = self.state.lock().expect("solver state lock poisoned");
        st.harness_loaded = false;
        st.loaded_player_js_url = None;
        st.minter_expires_at = None;
        st.page_loaded_tx = None;
        for (_, call) in st.pending.drain() {
            let _ = call.tx.send(Err("solver window closed".to_string()));
        }
        drop(st);

        if let Some(win) = self.app.get_webview_window(SOLVER_WINDOW_LABEL) {
            let _ = win.destroy();
        }
    }

    fn destroy_window(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.reset_window_state_without_gen_bump();
    }

    fn schedule_idle_close(&self, gen: u64) {
        let app = self.app.clone();
        let solve_lock = Arc::clone(&self.solve_lock);
        let state = Arc::clone(&self.state);
        let generation = Arc::clone(&self.generation);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(IDLE_CLOSE_TIMEOUT).await;
            let Ok(_solve_guard) = solve_lock.try_lock() else {
                return;
            };
            if generation.load(Ordering::SeqCst) != gen {
                return;
            }
            {
                let mut st = state.lock().expect("solver state lock poisoned");
                if generation.load(Ordering::SeqCst) != gen {
                    return;
                }
                st.harness_loaded = false;
                st.loaded_player_js_url = None;
                st.minter_expires_at = None;
                st.page_loaded_tx = None;
                st.pending.clear();
            }
            if let Some(win) = app.get_webview_window(SOLVER_WINDOW_LABEL) {
                let _ = win.destroy();
                tracing::debug!("Auto-closed idle hidden WebView2 solver");
            }
        });
    }

    async fn ensure_window_and_harness(&self, expected_gen: u64) -> CoreResult<WebviewWindow> {
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }
        {
            let st = self.state.lock().expect("solver state lock poisoned");
            if st.harness_loaded {
                if let Some(win) = self.app.get_webview_window(SOLVER_WINDOW_LABEL) {
                    return Ok(win);
                }
            }
        }

        self.reset_window_state_without_gen_bump();
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }

        let bootstrap_url = Url::parse(SOLVER_BOOTSTRAP_URL).map_err(|e| {
            CoreError::InnerTube(format!("invalid solver bootstrap url: {e}"))
        })?;

        let (loaded_tx, loaded_rx) = oneshot::channel::<()>();
        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.page_loaded_tx = Some(loaded_tx);
        }

        let state_for_nav = Arc::clone(&self.state);
        let state_for_load = Arc::clone(&self.state);

        let win = WebviewWindowBuilder::new(
            &self.app,
            SOLVER_WINDOW_LABEL,
            WebviewUrl::External(bootstrap_url),
        )
        .title("BitChord Playback Helper")
        .visible(false)
        .closable(false)
        .skip_taskbar(true)
        .decorations(false)
        .resizable(false)
        .focused(false)
        .incognito(true)
        .inner_size(1.0, 1.0)
        .position(-32000.0, -32000.0)
        .user_agent(WEB_USER_AGENT)
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_navigation(move |url| {
            match classify_solver_navigation(url) {
                SolverNavAction::ResultPayload => {
                    handle_solver_result_navigation(&state_for_nav, url);
                    false
                }
                SolverNavAction::Allow => true,
                SolverNavAction::Block => {
                    tracing::warn!(
                        scheme = %url.scheme(),
                        host = ?url.host_str(),
                        "Blocked external navigation in hidden WebView2 solver"
                    );
                    false
                }
            }
        })
        .on_page_load(move |_window, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                let mut st = state_for_load.lock().expect("solver state lock poisoned");
                if let Some(tx) = st.page_loaded_tx.take() {
                    let _ = tx.send(());
                }
            }
        })
        .build()
        .map_err(|e| CoreError::InnerTube(format!("failed to create hidden WebView2 solver: {e}")))?;

        match tokio::time::timeout(PAGE_LOAD_TIMEOUT, loaded_rx).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => {
                self.destroy_window();
                return Err(CoreError::InnerTube(
                    "hidden WebView2 solver closed during page load".to_string(),
                ));
            }
            Err(_) => {
                self.destroy_window();
                return Err(CoreError::InnerTube(
                    "hidden WebView2 solver page load timed out".to_string(),
                ));
            }
        }

        if self.generation.load(Ordering::SeqCst) != expected_gen {
            let _ = win.destroy();
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }

        if let Err(e) = win.eval(PO_TOKEN_AND_BRIDGE_JS) {
            self.destroy_window();
            return Err(CoreError::InnerTube(format!(
                "failed to inject WebView2 solver harness: {e}"
            )));
        }

        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            if self.generation.load(Ordering::SeqCst) != expected_gen {
                drop(st);
                let _ = win.destroy();
                return Err(CoreError::InnerTube(
                    "WebView2 solver aborted due to shutdown".to_string(),
                ));
            }
            st.harness_loaded = true;
        }
        Ok(win)
    }

    async fn eval_roundtrip(
        &self,
        win: &WebviewWindow,
        build_js: impl FnOnce(u64, &str) -> String,
    ) -> CoreResult<Value> {
        let id = self.next_req_id.fetch_add(1, Ordering::Relaxed);
        let nonce = Uuid::new_v4().simple().to_string();
        let (tx, rx) = oneshot::channel();
        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.pending.insert(id, PendingCall { nonce: nonce.clone(), tx });
        }

        let js = build_js(id, &nonce);
        if let Err(e) = win.eval(&js) {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.pending.remove(&id);
            drop(st);
            self.destroy_window();
            return Err(CoreError::InnerTube(format!(
                "WebView2 solver eval failed: {e}"
            )));
        }

        match tokio::time::timeout(EVAL_TIMEOUT, rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(msg))) => Err(CoreError::InnerTube(format!(
                "WebView2 solver script error: {}",
                sanitize_log_str(&msg, 120)
            ))),
            Ok(Err(_)) => {
                self.destroy_window();
                Err(CoreError::InnerTube(
                    "WebView2 solver callback dropped".to_string(),
                ))
            }
            Err(_) => {
                {
                    let mut st = self.state.lock().expect("solver state lock poisoned");
                    st.pending.remove(&id);
                }
                self.destroy_window();
                Err(CoreError::InnerTube(
                    "WebView2 solver eval timed out".to_string(),
                ))
            }
        }
    }

    async fn post_botguard(&self, url: &str, body: String) -> CoreResult<String> {
        let resp = self
            .http
            .post(url)
            .header("User-Agent", WEB_USER_AGENT)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json+protobuf")
            .header("x-goog-api-key", BOTGUARD_API_KEY)
            .header("x-user-agent", "grpc-web-javascript/0.1")
            .body(body)
            .send()
            .await
            .map_err(|e| CoreError::InnerTube(format!("BotGuard HTTP failed: {}", e.without_url())))?;

        let status = resp.status();
        if !status.is_success() {
            return Err(CoreError::InnerTube(format!(
                "BotGuard endpoint returned HTTP {}",
                status.as_u16()
            )));
        }
        resp.text()
            .await
            .map_err(|e| CoreError::InnerTube(format!("BotGuard body failed: {}", e.without_url())))
    }

    async fn ensure_po_token(
        &self,
        win: &WebviewWindow,
        session_id: &str,
        expected_gen: u64,
    ) -> CoreResult<String> {
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }
        {
            let st = self.state.lock().expect("solver state lock poisoned");
            if let Some((cached_sid, token, expires_at)) = &st.cached_po_token {
                if cached_sid == session_id && *expires_at > Instant::now() {
                    return Ok(token.clone());
                }
            }
        }

        let need_minter = {
            let st = self.state.lock().expect("solver state lock poisoned");
            st.minter_expires_at
                .is_none_or(|exp| exp <= Instant::now())
        };

        if need_minter {
            let create_raw = self
                .post_botguard(
                    BOTGUARD_CREATE_URL,
                    format!("[ \"{BOTGUARD_REQUEST_KEY}\" ]"),
                )
                .await?;
            let challenge = parse_challenge_data(&create_raw)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard Create parse: {e}")))?;
            let challenge_json = serde_json::to_string(&challenge)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard challenge serialize: {e}")))?;

            let bg_response_val = self
                .eval_roundtrip(win, |id, nonce| {
                    format!(
                        r#"(function(){{
                            var id={id},nonce={nonce_q},data={challenge_json};
                            try{{
                                window.__bc_runBotGuard(data).then(function(r){{
                                    window.__bc_send(id,nonce,{{ok:true,value:r}});
                                }},function(e){{
                                    window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                                }});
                            }}catch(e){{
                                window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                            }}
                        }})();"#,
                        nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                    )
                })
                .await?;

            let bg_response = bg_response_val
                .as_str()
                .ok_or_else(|| {
                    CoreError::InnerTube("BotGuard response was not a string".to_string())
                })?
                .to_string();

            let gen_it_body = serde_json::to_string(&[BOTGUARD_REQUEST_KEY, &bg_response])
                .map_err(|e| CoreError::InnerTube(format!("BotGuard GenerateIT serialize: {e}")))?;
            let gen_it_raw = self
                .post_botguard(BOTGUARD_GENERATE_IT_URL, gen_it_body)
                .await?;

            let (integrity_bytes, ttl_secs) = parse_integrity_token_data(&gen_it_raw)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard GenerateIT parse: {e}")))?;
            let integrity_json = serde_json::to_string(&integrity_bytes)
                .map_err(|e| CoreError::InnerTube(format!("BotGuard integrity serialize: {e}")))?;

            self.eval_roundtrip(win, |id, nonce| {
                format!(
                    r#"(function(){{
                        var id={id},nonce={nonce_q};
                        try{{
                            window.__bc_createPoTokenMinter({integrity_json}).then(function(){{
                                window.__bc_send(id,nonce,{{ok:true,value:true}});
                            }},function(e){{
                                window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                            }});
                        }}catch(e){{
                            window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                        }}
                    }})();"#,
                    nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .await?;

            let margin = Duration::from_secs(ttl_secs)
                .saturating_sub(INTEGRITY_MARGIN)
                .max(Duration::from_secs(60));
            let expires_at = Instant::now() + margin;
            commit_minter_expiry(&self.state, &self.generation, expected_gen, expires_at)?;
        }

        let ident_bytes = serde_json::to_string(session_id.as_bytes())
            .map_err(|e| CoreError::InnerTube(format!("session_id bytes serialize: {e}")))?;
        let token_val = self
            .eval_roundtrip(win, |id, nonce| {
                format!(
                    r#"(function(){{
                        var id={id},nonce={nonce_q};
                        try{{
                            window.__bc_obtainPoToken({ident_bytes}).then(function(tok){{
                                window.__bc_send(id,nonce,{{ok:true,value:tok}});
                            }},function(e){{
                                window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                            }});
                        }}catch(e){{
                            window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                        }}
                    }})();"#,
                    nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .await?;

        let token = token_val
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CoreError::InnerTube("empty poToken returned from WebView2".to_string()))?
            .to_string();

        commit_po_token(
            &self.state,
            &self.generation,
            expected_gen,
            session_id.to_string(),
            token.clone(),
            Duration::from_secs(600),
        )?;
        Ok(token)
    }

    async fn solve_ciphers(
        &self,
        win: &WebviewWindow,
        req: &WebRemixSolveRequest,
        expected_gen: u64,
    ) -> CoreResult<(HashMap<String, String>, HashMap<String, String>)> {
        if req.raw_n_params.is_empty() && req.raw_s_params.is_empty() {
            return Ok((HashMap::new(), HashMap::new()));
        }
        if self.generation.load(Ordering::SeqCst) != expected_gen {
            return Err(CoreError::InnerTube(
                "WebView2 solver aborted due to shutdown".to_string(),
            ));
        }

        let already_loaded = {
            let st = self.state.lock().expect("solver state lock poisoned");
            st.loaded_player_js_url.as_deref() == Some(req.player_js_url.as_str())
        };

        if !already_loaded {
            if !is_allowed_player_js_url(&req.player_js_url) {
                return Err(CoreError::InnerTube(
                    "rejected untrusted player_js_url".to_string(),
                ));
            }
            let Some(patched) = patch_player_js_exports_detailed(&req.player_js_body) else {
                tracing::warn!("Could not patch base.js exports for WebView2 cipher solving");
                return Ok((HashMap::new(), HashMap::new()));
            };
            tracing::debug!(
                video_id = %req.video_id,
                patch_has_n = patched.has_n,
                patch_has_s = patched.has_s,
                "Patched base.js exports for WebView2 cipher solving"
            );
            let wrapped_script = format!(
                r#"window._yt_player=window._yt_player||{{}};window.ytcfg=window.ytcfg||{{d:function(){{return {{}};}},get:function(){{return undefined;}},set:function(){{}}}};window.__bc_n=null;window.__bc_s=null;window.__bc_patch_err=null;try{{
{code}
}}catch(e){{window.__bc_patch_err=window.__bc_redact(e);}}"#,
                code = patched.code
            );
            win.eval(&wrapped_script).map_err(|e| {
                CoreError::InnerTube(format!("failed to evaluate patched player script: {e}"))
            })?;
            commit_loaded_player_js(
                &self.state,
                &self.generation,
                expected_gen,
                req.player_js_url.clone(),
            )?;
        }

        let n_json = serde_json::to_string(&req.raw_n_params)
            .map_err(|e| CoreError::InnerTube(format!("raw_n serialize: {e}")))?;
        let s_json = serde_json::to_string(&req.raw_s_params)
            .map_err(|e| CoreError::InnerTube(format!("raw_s serialize: {e}")))?;

        let result = self
            .eval_roundtrip(win, |id, nonce| {
                format!(
                    r#"(function(){{
                        var id={id},nonce={nonce_q},ns={n_json},ss={s_json};
                        try{{
                            var outN={{}},outS={{}},nErr=null;
                            var hasN=typeof window.__bc_n==="function",hasS=typeof window.__bc_s==="function";
                            if(hasN){{
                                for(var i=0;i<ns.length;i++){{
                                    try{{
                                        var r=window.__bc_n(ns[i]);
                                        if(typeof r==="string"&&r.length>0&&r!==ns[i]&&r.indexOf("enhanced_except_")!==0){{outN[ns[i]]=r;}}
                                    }}catch(ne){{
                                        if(nErr===null){{nErr=window.__bc_redact(ne,ns[i]);}}
                                    }}
                                }}
                            }}
                            if(hasS){{
                                for(var j=0;j<ss.length;j++){{
                                    var sr=window.__bc_s(ss[j]);
                                    if(typeof sr==="string"&&sr.length>0){{outS[ss[j]]=sr;}}
                                }}
                            }}
                            window.__bc_send(id,nonce,{{ok:true,value:{{n:outN,s:outS,hasN:hasN,hasS:hasS,patchErr:window.__bc_patch_err||null,nErr:nErr}}}});
                        }}catch(e){{
                            window.__bc_send(id,nonce,{{ok:false,error:window.__bc_redact(e)}});
                        }}
                    }})();"#,
                    nonce_q = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into())
                )
            })
            .await?;

        let has_n = result.get("hasN").and_then(Value::as_bool).unwrap_or(false);
        let has_s = result.get("hasS").and_then(Value::as_bool).unwrap_or(false);
        let patch_err = result
            .get("patchErr")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_log_str(s, 120));
        let n_err = result
            .get("nErr")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| sanitize_log_str(s, 120));

        let mut solved_n = HashMap::new();
        if let Some(obj) = result.get("n").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() && s != k && !s.starts_with("enhanced_except_") {
                        solved_n.insert(k.clone(), s.to_string());
                    }
                }
            }
        }
        let mut solved_s = HashMap::new();
        if let Some(obj) = result.get("s").and_then(Value::as_object) {
            for (k, v) in obj {
                if let Some(s) = v.as_str() {
                    if !s.is_empty() {
                        solved_s.insert(k.clone(), s.to_string());
                    }
                }
            }
        }

        if patch_err.is_some()
            || (!req.raw_n_params.is_empty() && (!has_n || n_err.is_some()))
            || (!req.raw_s_params.is_empty() && !has_s)
        {
            tracing::warn!(
                video_id = %req.video_id,
                has_n,
                has_s,
                patch_err = ?patch_err,
                n_err = ?n_err,
                n_requested = req.raw_n_params.len(),
                s_requested = req.raw_s_params.len(),
                n_solved = solved_n.len(),
                s_solved = solved_s.len(),
                "WebView2 cipher evaluation reported export or runtime diagnostics"
            );
        } else {
            tracing::debug!(
                video_id = %req.video_id,
                has_n,
                has_s,
                patch_err = ?patch_err,
                n_err = ?n_err,
                n_requested = req.raw_n_params.len(),
                s_requested = req.raw_s_params.len(),
                n_solved = solved_n.len(),
                s_solved = solved_s.len(),
                "WebView2 cipher evaluation diagnostics"
            );
        }
        Ok((solved_n, solved_s))
    }
}

impl WebRemixSolver for WebView2RemixSolver {
    fn solve<'a>(
        &'a self,
        req: WebRemixSolveRequest,
    ) -> Pin<Box<dyn Future<Output = CoreResult<WebRemixSolveResult>> + Send + 'a>> {
        Box::pin(async move {
            let _guard = self.solve_lock.lock().await;
            let expected_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;

            let session_id = req
                .visitor_data
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&req.video_id)
                .to_string();

            // Fast path: if no unresolved ciphers and PO Token is still fresh, avoid spawning WebView2.
            if req.raw_n_params.is_empty() && req.raw_s_params.is_empty() {
                let cached = {
                    let st = self.state.lock().expect("solver state lock poisoned");
                    st.cached_po_token
                        .as_ref()
                        .filter(|(sid, _, exp)| sid == &session_id && *exp > Instant::now())
                        .map(|(_, tok, _)| tok.clone())
                };
                if let Some(po_token) = cached {
                    tracing::debug!(
                        video_id = %req.video_id,
                        pot_ok = true,
                        n_solved_count = 0usize,
                        s_solved_count = 0usize,
                        "WebView2 solver served cached PO token"
                    );
                    return Ok(WebRemixSolveResult {
                        solved_n: HashMap::new(),
                        solved_s: HashMap::new(),
                        po_token: Some(po_token),
                    });
                }
            }

            let win = self.ensure_window_and_harness(expected_gen).await?;

            let n_requested_count = req.raw_n_params.len();
            let s_requested_count = req.raw_s_params.len();
            let (solved_n, solved_s) = match self.solve_ciphers(&win, &req, expected_gen).await {
                Ok(pair) => {
                    tracing::debug!(
                        video_id = %req.video_id,
                        n_requested_count,
                        s_requested_count,
                        n_solved_count = pair.0.len(),
                        s_solved_count = pair.1.len(),
                        "WebView2 cipher solve completed"
                    );
                    pair
                }
                Err(e) => {
                    let sanitized = sanitize_log_error(&e);
                    tracing::warn!(
                        video_id = %req.video_id,
                        n_requested_count,
                        s_requested_count,
                        n_solved_count = 0usize,
                        s_solved_count = 0usize,
                        error = %sanitized,
                        "WebView2 cipher solve failed"
                    );
                    (HashMap::new(), HashMap::new())
                }
            };

            let po_token = match self.ensure_po_token(&win, &session_id, expected_gen).await {
                Ok(tok) => {
                    tracing::debug!(
                        video_id = %req.video_id,
                        pot_ok = true,
                        "WebView2 PO token ready"
                    );
                    Some(tok)
                }
                Err(e) => {
                    let sanitized = sanitize_log_error(&e);
                    tracing::warn!(
                        video_id = %req.video_id,
                        pot_ok = false,
                        error = %sanitized,
                        "WebView2 PO token minting failed"
                    );
                    None
                }
            };

            if self.generation.load(Ordering::SeqCst) != expected_gen {
                return Err(CoreError::InnerTube(
                    "WebView2 solver aborted due to shutdown".to_string(),
                ));
            }
            let idle_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
            self.schedule_idle_close(idle_gen);

            let missing_n = !req.raw_n_params.is_empty() && solved_n.is_empty();
            let missing_s = !req.raw_s_params.is_empty() && solved_s.is_empty();
            let pot_ok = po_token.is_some();
            if po_token.is_none() && (missing_n || missing_s || (req.raw_n_params.is_empty() && req.raw_s_params.is_empty())) {
                tracing::warn!(
                    video_id = %req.video_id,
                    pot_ok = false,
                    n_solved_count = solved_n.len(),
                    s_solved_count = solved_s.len(),
                    missing_n,
                    missing_s,
                    "WebView2 solver failed to produce PO token or cipher solution"
                );
                return Err(CoreError::InnerTube(
                    "WebView2 solver failed to produce PO token or cipher solution".to_string(),
                ));
            }

            tracing::debug!(
                video_id = %req.video_id,
                pot_ok,
                n_solved_count = solved_n.len(),
                s_solved_count = solved_s.len(),
                "WebView2 solver finished"
            );

            Ok(WebRemixSolveResult {
                solved_n,
                solved_s,
                po_token,
            })
        })
    }

    fn shutdown(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        {
            let mut st = self.state.lock().expect("solver state lock poisoned");
            st.cached_po_token = None;
            st.minter_expires_at = None;
            st.loaded_player_js_url = None;
            st.harness_loaded = false;
            st.page_loaded_tx = None;
            for (_, call) in st.pending.drain() {
                let _ = call.tx.send(Err("solver shutdown".to_string()));
            }
        }
        if let Some(win) = self.app.get_webview_window(SOLVER_WINDOW_LABEL) {
            let _ = win.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_solver_navigation_strictly() {
        assert_eq!(
            classify_solver_navigation(
                &Url::parse("https://bitchord-solver.invalid/result?id=1&nonce=a&payload=b").unwrap()
            ),
            SolverNavAction::ResultPayload
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://www.youtube.com/robots.txt").unwrap()),
            SolverNavAction::Allow
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://jnn-pa.googleapis.com/$rpc/foo").unwrap()),
            SolverNavAction::Allow
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("http://www.youtube.com/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://evil.example.com/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("tauri://localhost/index.html").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("javascript:alert(1)").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://www.youtube.com:8443/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse("https://user@www.youtube.com/").unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(&Url::parse(concat!("https://", "user", ":", "pass", "@music.youtube.com/")).unwrap()),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(
                &Url::parse("https://user@bitchord-solver.invalid/result?id=1&nonce=a&payload=b")
                    .unwrap()
            ),
            SolverNavAction::Block
        );
        assert_eq!(
            classify_solver_navigation(
                &Url::parse("https://bitchord-solver.invalid:8443/result?id=1&nonce=a&payload=b")
                    .unwrap()
            ),
            SolverNavAction::Block
        );

        assert!(is_allowed_solver_redirect_target(
            &Url::parse("https://www.youtube.com/api/jnn/v1/Create").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("http://www.youtube.com/").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("https://www.youtube.com:8443/").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("https://user@www.youtube.com/").unwrap()
        ));
        assert!(!is_allowed_solver_redirect_target(
            &Url::parse("https://evil.example.com/").unwrap()
        ));
    }

    #[test]
    fn parses_result_url_and_base64url() {
        let payload = base64url_encode(br#"{"ok":true,"value":{"n":{"a":"b"}}}"#);
        let raw = format!(
            "https://bitchord-solver.invalid/result?id=42&nonce=abc123&payload={payload}"
        );
        let url = Url::parse(&raw).unwrap();
        let (id, nonce, b64) = parse_result_url(&url).unwrap();
        assert_eq!(id, 42);
        assert_eq!(nonce, "abc123");
        let bytes = base64_decode_lenient(&b64).unwrap();
        let val: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(val["ok"], true);
        assert_eq!(val["value"]["n"]["a"], "b");
    }

    #[test]
    fn parses_unscrambled_and_scrambled_challenge_data() {
        let unscrambled = json!([[
            "msg1",
            ["safeScript"],
            Value::Null,
            "hash1",
            "prog1",
            "bgGlobal",
            Value::Null,
            "expBlob"
        ]])
        .to_string();
        let parsed = parse_challenge_data(&unscrambled).unwrap();
        assert_eq!(parsed["messageId"], "msg1");
        assert_eq!(
            parsed["interpreterJavascript"]["privateDoNotAccessOrElseSafeScriptWrappedValue"],
            "safeScript"
        );
        assert_eq!(parsed["globalName"], "bgGlobal");
        assert_eq!(parsed["clientExperimentsStateBlob"], "expBlob");

        let inner = json!([
            "msg2",
            ["interp2"],
            ["trusted2"],
            "hash2",
            "prog2",
            "bg2",
            Value::Null,
            "exp2"
        ])
        .to_string();
        let scrambled_bytes: Vec<u8> = inner.bytes().map(|b| b.wrapping_sub(97)).collect();
        let scrambled_b64 = base64url_encode(&scrambled_bytes);
        let scrambled = json!([Value::Null, scrambled_b64]).to_string();
        let parsed2 = parse_challenge_data(&scrambled).unwrap();
        assert_eq!(parsed2["messageId"], "msg2");
        assert_eq!(parsed2["program"], "prog2");
        assert_eq!(parsed2["globalName"], "bg2");
    }

    #[test]
    fn parses_integrity_token_data() {
        let b64 = base64url_encode(&[1, 2, 3, 255]);
        let raw = json!([b64, 43200]).to_string();
        let (bytes, ttl) = parse_integrity_token_data(&raw).unwrap();
        assert_eq!(bytes, vec![1, 2, 3, 255]);
        assert_eq!(ttl, 43200);
    }

    #[test]
    fn sanitizes_log_errors_without_leaking_urls_or_tokens() {
        let sensitive = CoreError::InnerTube(
            "failed fetching https://rr1.googlevideo.com/videoplayback?sig=SECRET&pot=TOK with key=AIza123 and SAPISID=abc".to_string(),
        );
        let sanitized = sanitize_log_error(&sensitive);
        assert!(!sanitized.contains("https://"));
        assert!(!sanitized.contains("SECRET"));
        assert!(!sanitized.contains("TOK"));
        assert!(!sanitized.contains("AIza123"));
        assert!(!sanitized.contains("SAPISID=abc"));
        assert!(sanitized.contains("[redacted]"));

        let benign = CoreError::InnerTube("BotGuard endpoint returned HTTP 403".to_string());
        assert_eq!(
            sanitize_log_error(&benign),
            "InnerTube API error: BotGuard endpoint returned HTTP 403"
        );

        let long = CoreError::InnerTube("x".repeat(350));
        assert!(sanitize_log_error(&long).chars().count() <= 200);

        let spaced = concat!(
            "Failed with n: N_SECRET, s = S_SECRET, \"visitorData\": \"CgtSecret\", ",
            "Cookie: SID=abc; SAPISID=cookSecret, SAPISIDHASH 123_hash"
        );
        let red_spaced = sanitize_log_str(spaced, 200);
        assert!(!red_spaced.contains("N_SECRET"));
        assert!(!red_spaced.contains("S_SECRET"));
        assert!(!red_spaced.contains("CgtSecret"));
        assert!(!red_spaced.contains("cookSecret"));
        assert!(!red_spaced.contains("123_hash"));
        assert!(red_spaced.contains("[redacted]"));
    }

    #[test]
    fn nonce_mismatch_leaves_pending_entry_intact_until_real_nonce_arrives() {
        let state = Mutex::new(InnerState::default());
        let (tx, mut rx) = oneshot::channel::<Result<Value, String>>();
        {
            let mut st = state.lock().unwrap();
            st.pending.insert(
                7,
                PendingCall {
                    nonce: "real_nonce".to_string(),
                    tx,
                },
            );
        }

        // Unknown id: no-op, pending entry untouched.
        let unknown_id = Url::parse(
            "https://bitchord-solver.invalid/result?id=999&nonce=real_nonce&payload=e30",
        )
        .unwrap();
        handle_solver_result_navigation(&state, &unknown_id);
        assert!(state.lock().unwrap().pending.contains_key(&7));

        // Mismatched nonce with invalid base64: entry MUST remain intact and receiver still open.
        let bad_nonce = Url::parse(
            "https://bitchord-solver.invalid/result?id=7&nonce=wrong_nonce&payload=%%%bad%%%",
        )
        .unwrap();
        handle_solver_result_navigation(&state, &bad_nonce);
        assert!(state.lock().unwrap().pending.contains_key(&7));
        assert!(rx.try_recv().is_err());

        // Matching (id, nonce): consumes pending entry and delivers decoded JSON value.
        let payload = base64url_encode(br#"{"ok":true,"value":"done"}"#);
        let good = Url::parse(&format!(
            "https://bitchord-solver.invalid/result?id=7&nonce=real_nonce&payload={payload}"
        ))
        .unwrap();
        handle_solver_result_navigation(&state, &good);
        assert!(!state.lock().unwrap().pending.contains_key(&7));
        assert_eq!(rx.try_recv().unwrap().unwrap(), Value::String("done".to_string()));
    }

    #[test]
    fn stale_generation_aborts_state_commits_after_shutdown() {
        let state = Mutex::new(InnerState::default());
        let generation = AtomicU64::new(1);
        let expected_gen = 1;

        // Simulate concurrent shutdown() bumping generation.
        generation.fetch_add(1, Ordering::SeqCst);

        assert!(commit_loaded_player_js(
            &state,
            &generation,
            expected_gen,
            "https://www.youtube.com/s/player/abcd1234/base.js".to_string(),
        )
        .is_err());
        assert!(commit_minter_expiry(
            &state,
            &generation,
            expected_gen,
            Instant::now() + Duration::from_secs(600),
        )
        .is_err());
        assert!(commit_po_token(
            &state,
            &generation,
            expected_gen,
            "sess1".to_string(),
            "po_tok".to_string(),
            Duration::from_secs(600),
        )
        .is_err());

        let st = state.lock().unwrap();
        assert!(st.loaded_player_js_url.is_none());
        assert!(st.minter_expires_at.is_none());
        assert!(st.cached_po_token.is_none());
    }
}
