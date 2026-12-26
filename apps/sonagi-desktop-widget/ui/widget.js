(function () {
  "use strict";

  var TASKS_KEY = "sonagi-widget-tasks-v1";
  var WEEKDAYS_KO = ["일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"];

  function getInvoke() {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke;
    }
    return null;
  }

  function pad2(num) {
    return String(num).padStart(2, "0");
  }

  function formatUtcOffset(date) {
    var offsetMin = -date.getTimezoneOffset();
    var sign = offsetMin >= 0 ? "+" : "-";
    var abs = Math.abs(offsetMin);
    var hours = Math.floor(abs / 60);
    var mins = abs % 60;
    return mins === 0 ? "UTC" + sign + hours : "UTC" + sign + hours + ":" + pad2(mins);
  }

  function updateClock() {
    var timeEl = document.getElementById("clock-time");
    var dateEl = document.getElementById("clock-date");
    var tzEl = document.getElementById("clock-tz");
    var now = new Date();
    if (timeEl) {
      timeEl.textContent = pad2(now.getHours()) + ":" + pad2(now.getMinutes()) + ":" + pad2(now.getSeconds());
    }
    if (dateEl) {
      dateEl.textContent =
        now.getFullYear() + "년 " + (now.getMonth() + 1) + "월 " + now.getDate() + "일 " + WEEKDAYS_KO[now.getDay()];
    }
    if (tzEl) {
      tzEl.textContent = formatUtcOffset(now);
    }
  }

  function loadTasks() {
    try {
      var raw = localStorage.getItem(TASKS_KEY);
      if (!raw) {
        return [];
      }
      var parsed = JSON.parse(raw);
      if (!Array.isArray(parsed)) {
        return [];
      }
      return parsed.filter(function (item) {
        return item && typeof item.id === "string" && typeof item.text === "string" && typeof item.done === "boolean";
      });
    } catch (_err) {
      return [];
    }
  }

  function saveTasks(tasks) {
    try {
      localStorage.setItem(TASKS_KEY, JSON.stringify(tasks));
    } catch (_err) {
      // Ignore storage quota errors in restricted WebView sessions.
    }
  }

  function createSvgIcon(paths, size) {
    var ns = "http://www.w3.org/2000/svg";
    var svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", String(size));
    svg.setAttribute("height", String(size));
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("fill", "none");
    svg.setAttribute("aria-hidden", "true");
    paths.forEach(function (d) {
      var path = document.createElementNS(ns, "path");
      path.setAttribute("d", d);
      path.setAttribute("stroke", "currentColor");
      path.setAttribute("stroke-width", "2.2");
      path.setAttribute("stroke-linecap", "round");
      path.setAttribute("stroke-linejoin", "round");
      svg.appendChild(path);
    });
    return svg;
  }

  var tasks = loadTasks();

  function renderTasks() {
    var listEl = document.getElementById("task-list");
    var emptyEl = document.getElementById("task-empty");
    var countEl = document.getElementById("task-count");
    var clearBtn = document.getElementById("clear-done-btn");
    if (!listEl || !emptyEl || !countEl || !clearBtn) {
      return;
    }

    while (listEl.firstChild) {
      listEl.removeChild(listEl.firstChild);
    }

    var doneCount = 0;
    tasks.forEach(function (task) {
      if (task.done) {
        doneCount += 1;
      }

      var li = document.createElement("li");
      li.className = task.done ? "task-item is-done" : "task-item";

      var toggleBtn = document.createElement("button");
      toggleBtn.type = "button";
      toggleBtn.className = "task-toggle";
      toggleBtn.setAttribute("aria-pressed", task.done ? "true" : "false");
      toggleBtn.setAttribute("aria-label", task.done ? "완료 취소" : "완료 표시");
      toggleBtn.appendChild(createSvgIcon(["M5 12.5l4.5 4.5L19 7.5"], 13));
      toggleBtn.addEventListener("click", function () {
        task.done = !task.done;
        saveTasks(tasks);
        renderTasks();
      });

      var textSpan = document.createElement("span");
      textSpan.className = "task-text";
      textSpan.textContent = task.text;

      var deleteBtn = document.createElement("button");
      deleteBtn.type = "button";
      deleteBtn.className = "task-delete";
      deleteBtn.setAttribute("aria-label", "할 일 삭제");
      deleteBtn.appendChild(createSvgIcon(["M6 6l12 12", "M18 6L6 18"], 13));
      deleteBtn.addEventListener("click", function () {
        tasks = tasks.filter(function (entry) {
          return entry.id !== task.id;
        });
        saveTasks(tasks);
        renderTasks();
      });

      li.appendChild(toggleBtn);
      li.appendChild(textSpan);
      li.appendChild(deleteBtn);
      listEl.appendChild(li);
    });

    countEl.textContent = doneCount + " / " + tasks.length;
    emptyEl.classList.toggle("hidden", tasks.length > 0);
    clearBtn.classList.toggle("hidden", doneCount === 0);
  }

  function setStatus(message, kind) {
    var statusEl = document.getElementById("url-status");
    if (!statusEl) {
      return;
    }
    statusEl.textContent = message;
    statusEl.className = "status-msg";
    if (kind === "error") {
      statusEl.classList.add("is-error");
    } else if (kind === "ok") {
      statusEl.classList.add("is-ok");
    }
  }

  function validateClientUrl(raw) {
    var trimmed = raw.trim();
    if (!trimmed) {
      return { ok: false, error: "연결할 https:// URL을 입력하세요." };
    }
    var parsed;
    try {
      parsed = new URL(trimmed);
    } catch (_err) {
      return { ok: false, error: "올바른 URL 형식이 아닙니다." };
    }
    if (parsed.protocol !== "https:") {
      return { ok: false, error: "보안을 위해 https:// 주소만 연결할 수 있습니다." };
    }
    if (!parsed.hostname) {
      return { ok: false, error: "호스트 이름이 없습니다." };
    }
    if (parsed.hostname.toLowerCase() === "tauri.localhost") {
      return { ok: false, error: "로컬 내부 주소는 대시보드로 설정할 수 없습니다." };
    }
    if (parsed.username || parsed.password) {
      return { ok: false, error: "URL에 인증 정보를 포함할 수 없습니다." };
    }
    return { ok: true, value: parsed.toString() };
  }

  function initConfig() {
    var invoke = getInvoke();
    if (!invoke) {
      return;
    }
    invoke("get_widget_config")
      .then(function (cfg) {
        if (!cfg) {
          return;
        }
        var urlInput = document.getElementById("url-input");
        if (urlInput && cfg.custom_url) {
          urlInput.value = cfg.custom_url;
          setStatus("저장된 URL이 입력되어 있습니다. 다시 연결할 수 있습니다.", "ok");
        }
        var versionEl = document.getElementById("app-version");
        if (versionEl && cfg.version) {
          versionEl.textContent = "v" + cfg.version;
        }
      })
      .catch(function (_err) {
        // Ignore gracefully when running standalone in a browser preview.
      });
  }

  function init() {
    updateClock();
    setInterval(updateClock, 1000);
    renderTasks();
    initConfig();

    var taskForm = document.getElementById("task-form");
    var taskInput = document.getElementById("task-input");
    if (taskForm && taskInput) {
      taskForm.addEventListener("submit", function (event) {
        event.preventDefault();
        var text = taskInput.value.trim();
        if (!text) {
          return;
        }
        tasks.unshift({
          id: String(Date.now()) + "-" + String(Math.random()).slice(2, 8),
          text: text,
          done: false
        });
        taskInput.value = "";
        saveTasks(tasks);
        renderTasks();
        taskInput.focus();
      });
    }

    var clearBtn = document.getElementById("clear-done-btn");
    if (clearBtn) {
      clearBtn.addEventListener("click", function () {
        tasks = tasks.filter(function (task) {
          return !task.done;
        });
        saveTasks(tasks);
        renderTasks();
      });
    }

    var urlForm = document.getElementById("url-form");
    var urlInput = document.getElementById("url-input");
    var connectBtn = document.getElementById("connect-btn");
    if (urlForm && urlInput && connectBtn) {
      urlForm.addEventListener("submit", function (event) {
        event.preventDefault();
        var check = validateClientUrl(urlInput.value);
        if (!check.ok) {
          setStatus(check.error, "error");
          return;
        }

        var invoke = getInvoke();
        if (!invoke) {
          setStatus("데스크톱 앱 환경에서만 연결할 수 있습니다.", "error");
          return;
        }

        connectBtn.disabled = true;
        setStatus("연결 확인 중...", "");
        invoke("set_dashboard_url", { url: check.value })
          .then(function (outcome) {
            if (outcome && outcome.reachable === false) {
              setStatus("현재 응답하지 않습니다. 오프라인 안내 화면으로 이동합니다.", "error");
            } else {
              setStatus("대시보드를 여는 중...", "ok");
            }
          })
          .catch(function (err) {
            setStatus(typeof err === "string" ? err : "URL 연결에 실패했습니다.", "error");
          })
          .finally(function () {
            connectBtn.disabled = false;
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
