(function () {
  "use strict";

  function getInvoke() {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke;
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

  function init() {
    var invoke = getInvoke();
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

    if (retryBtn) {
      retryBtn.addEventListener("click", function () {
        if (!invoke) {
          setStatus("데스크톱 앱 환경에서만 재시도할 수 있습니다.", true);
          return;
        }
        retryBtn.disabled = true;
        setStatus("연결 확인 중...", false);
        invoke("retry_dashboard_url")
          .then(function (outcome) {
            if (outcome && outcome.reachable === false) {
              setStatus("아직 연결되지 않았습니다. 네트워크를 확인하세요.", true);
            } else {
              setStatus("대시보드를 여는 중...", false);
            }
          })
          .catch(function (err) {
            setStatus(typeof err === "string" ? err : "다시 연결하지 못했습니다.", true);
          })
          .finally(function () {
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
