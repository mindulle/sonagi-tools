(function () {
  "use strict";

  var RECOVERY_EVENT = "sonagi://recovery-status";
  var nextRetryDeadlineMs = 0;
  var latestSnapshot = null;

  function getInvoke() {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke;
    }
    return null;
  }

  function getEventListen() {
    if (window.__TAURI__ && window.__TAURI__.event && typeof window.__TAURI__.event.listen === "function") {
      return window.__TAURI__.event.listen;
    }
    return null;
  }

  function setStatus(message, isError) {
    var statusEl = document.getElementById("fallback-status");
    if (!statusEl) {
      return;
    }
    statusEl.textContent = message;
    statusEl.className = isError ? "status is-error" : "status";
  }

  function renderCountdown() {
    var countdownEl = document.getElementById("retry-countdown");
    if (!countdownEl || !latestSnapshot) {
      return;
    }
    if (latestSnapshot.probing) {
      countdownEl.textContent = "연결 확인 중...";
      return;
    }
    if (!latestSnapshot.active) {
      countdownEl.textContent = "연결 완료";
      return;
    }
    var remainingMs = Math.max(0, nextRetryDeadlineMs - Date.now());
    var remainingSec = Math.max(1, Math.ceil(remainingMs / 1000));
    countdownEl.textContent = remainingSec + "초 후 자동 재시도";
  }

  function applySnapshot(snapshot) {
    if (!snapshot) {
      return;
    }
    latestSnapshot = snapshot;

    var titleEl = document.getElementById("fallback-title");
    var attemptEl = document.getElementById("attempt-counter");
    var badgeTextEl = document.getElementById("waiting-badge-text");
    var hintEl = document.getElementById("saved-url-hint");
    var retryBtn = document.getElementById("retry-btn");

    if (titleEl && snapshot.headline) {
      titleEl.textContent = snapshot.headline;
    }

    if (attemptEl) {
      var attemptNum = typeof snapshot.attempt === "number" && snapshot.attempt > 0 ? snapshot.attempt : 1;
      attemptEl.textContent = "시도 #" + String(attemptNum);
    }

    if (badgeTextEl) {
      if (snapshot.probing) {
        badgeTextEl.textContent = "CHECKING";
      } else if (snapshot.active) {
        badgeTextEl.textContent = "WAITING";
      } else {
        badgeTextEl.textContent = "READY";
      }
    }

    if (hintEl && snapshot.target_url) {
      hintEl.textContent = snapshot.target_url;
    }

    if (snapshot.detail) {
      setStatus(snapshot.detail, false);
    }

    if (retryBtn) {
      retryBtn.disabled = Boolean(snapshot.probing);
    }

    if (snapshot.probing || !snapshot.active) {
      nextRetryDeadlineMs = 0;
    } else if (typeof snapshot.next_retry_ms === "number" && snapshot.next_retry_ms > 0) {
      nextRetryDeadlineMs = Date.now() + snapshot.next_retry_ms;
    }

    renderCountdown();
  }

  function init() {
    var invoke = getInvoke();
    var listen = getEventListen();
    var hintEl = document.getElementById("saved-url-hint");
    var retryBtn = document.getElementById("retry-btn");
    var localBtn = document.getElementById("local-mode-btn");

    if (invoke && hintEl) {
      invoke("get_widget_config")
        .then(function (cfg) {
          if (cfg && cfg.custom_url) {
            hintEl.textContent = cfg.custom_url;
          } else {
            hintEl.textContent = "저장된 대시보드 URL이 없습니다.";
          }
        })
        .catch(function (_err) {
          hintEl.textContent = "설정 정보를 불러오지 못했습니다.";
        });
    }

    if (invoke) {
      invoke("get_recovery_status")
        .then(function (snapshot) {
          applySnapshot(snapshot);
        })
        .catch(function (_err) {
          // Wait for live event updates if initial query fails.
        });
    }

    if (listen) {
      listen(RECOVERY_EVENT, function (event) {
        if (event && event.payload) {
          applySnapshot(event.payload);
        }
      }).catch(function (_err) {
        // Fallback polling below handles environments without event permissions.
      });
    }

    // Keep the countdown responsive every second and periodically sync snapshot
    // in case an event fired before the listener finished binding.
    setInterval(renderCountdown, 500);
    if (invoke) {
      setInterval(function () {
        invoke("get_recovery_status")
          .then(function (snapshot) {
            if (snapshot && (!latestSnapshot || snapshot.attempt !== latestSnapshot.attempt || snapshot.probing !== latestSnapshot.probing || snapshot.active !== latestSnapshot.active)) {
              applySnapshot(snapshot);
            }
          })
          .catch(function (_err) {
            // Ignore transient IPC errors while navigating away.
          });
      }, 2000);
    }

    if (retryBtn) {
      retryBtn.addEventListener("click", function () {
        if (!invoke) {
          setStatus("데스크톱 앱 환경에서만 재시도할 수 있습니다.", true);
          return;
        }
        retryBtn.disabled = true;
        setStatus("지금 다시 연결을 확인하고 있습니다...", false);
        invoke("retry_dashboard_url")
          .then(function (snapshot) {
            applySnapshot(snapshot);
          })
          .catch(function (err) {
            setStatus(typeof err === "string" ? err : "다시 연결하지 못했습니다.", true);
            retryBtn.disabled = false;
          });
      });
    }

    if (localBtn) {
      localBtn.addEventListener("click", function () {
        if (!invoke) {
          window.location.href = "index.html";
          return;
        }
        localBtn.disabled = true;
        invoke("open_local_mode")
          .catch(function (err) {
            setStatus(typeof err === "string" ? err : "로컬 모드로 전환하지 못했습니다.", true);
            localBtn.disabled = false;
          });
      });
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
