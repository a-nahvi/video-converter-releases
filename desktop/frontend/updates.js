"use strict";

function initializeUpdates({ invoke, listen, autoCheck, onOpenUpdate, canInstall, onInstalling }) {
  const check = document.getElementById("check-update-now");
  const indicator = document.getElementById("update-indicator");
  const version = document.getElementById("installed-version");
  const availableVersion = document.getElementById("available-version");
  const availableCard = document.getElementById("available-version-card");
  const message = document.getElementById("update-message");
  const progress = document.getElementById("update-progress");
  const download = document.getElementById("update-download");
  const downloadLabel = document.getElementById("update-download-label");
  const error = document.getElementById("update-error");
  const notice = document.getElementById("update-notice");
  const noticeVersion = document.getElementById("notice-version");
  let status = { phase: "idle" };
  let initialized = false;
  let updatePageVisible = false;
  let checkedAutomatically = false;
  let requestingCheck = false;
  let requestingDownload = false;
  let installTimer;
  let startupCheckTimer;
  let periodicCheckTimer;
  let requestingInstall = false;
  let notifiedVersion;
  let dismissedVersion;
  const offeredPhases = ["available", "manual"];
  const busyPhases = ["checking", "downloading", "ready", "installing"];

  function render() {
    const offered = offeredPhases.includes(status.phase);
    const updateVersion = status.availableVersion ?? "";
    const messageKey = status.phase === "idle" && !autoCheck ? "update_idle_manual" : `update_${status.phase}`;
    message.textContent = i18n.t(messageKey, { version: updateVersion });
    check.disabled = !initialized || requestingCheck || requestingDownload || busyPhases.includes(status.phase);
    indicator.hidden = !offered && !["downloading", "ready", "installing"].includes(status.phase);
    progress.hidden = status.phase !== "downloading";
    download.hidden = !offered;
    download.disabled = requestingCheck || requestingDownload;
    downloadLabel.textContent = i18n.t(status.phase === "manual" ? "downloadUpdatePackage" : "downloadAndInstall");
    availableCard.hidden = !updateVersion;
    availableVersion.textContent = updateVersion;
    notice.hidden = !autoCheck || !offered || updatePageVisible
      || notifiedVersion !== updateVersion || dismissedVersion === updateVersion;
    noticeVersion.textContent = updateVersion;
    if (status.phase === "downloading" && status.total > 0) {
      const percent = Math.min(100, 100 * status.downloaded / status.total);
      progress.value = percent;
      progress.title = i18n.formats.percent.format(percent / 100);
    } else {
      progress.removeAttribute("value");
      progress.removeAttribute("title");
    }
    error.hidden = !status.error;
    error.textContent = status.error || "";
  }

  function queueInstall() {
    clearTimeout(installTimer);
    if (status.phase === "ready" && !requestingInstall) installTimer = setTimeout(installIfIdle, 1100);
  }

  async function installIfIdle() {
    if (status.phase !== "ready" || requestingInstall) return;
    if (!canInstall()) { queueInstall(); return; }
    requestingInstall = true;
    try {
      onInstalling(true);
      await invoke("install_prepared_update");
    } catch (details) {
      status = { phase: "error", error: String(details) };
      render();
    } finally {
      requestingInstall = false;
      onInstalling(false);
      queueInstall();
    }
  }

  async function checkNow(automatic) {
    if (!initialized || requestingCheck || requestingDownload || busyPhases.includes(status.phase)
      || (automatic && !autoCheck)) return;
    requestingCheck = true;
    checkedAutomatically = automatic;
    render();
    try {
      await invoke("check_for_updates", { automatic });
    } catch (details) {
      status = { phase: "error", error: String(details) };
    } finally {
      requestingCheck = false;
      render();
    }
  }

  function scheduleChecks() {
    clearTimeout(startupCheckTimer);
    clearInterval(periodicCheckTimer);
    if (!initialized || !autoCheck) return;
    startupCheckTimer = setTimeout(() => void checkNow(true), 3800);
    periodicCheckTimer = setInterval(() => void checkNow(true), 6 * 60 * 60 * 1000);
  }

  async function downloadOfferedUpdate() {
    if (!offeredPhases.includes(status.phase) || requestingCheck || requestingDownload) return;
    requestingDownload = true;
    render();
    try {
      const command = status.phase === "manual" ? "open_update_download" : "download_update";
      await invoke(command);
    } catch (details) {
      status = { ...status, error: String(details) };
    } finally {
      requestingDownload = false;
      render();
    }
  }

  check.addEventListener("click", () => void checkNow(false));
  download.addEventListener("click", downloadOfferedUpdate);
  document.getElementById("view-update-notice").addEventListener("click", onOpenUpdate);
  document.getElementById("dismiss-update-notice").addEventListener("click", () => {
    dismissedVersion = status.availableVersion;
    render();
    document.querySelector('#app-nav [aria-current="page"]')?.focus({ preventScroll: true });
  });
  document.addEventListener("language-changed", render);

  async function start() {
    try {
      await listen("update-status", ({ payload }) => {
        status = payload;
        if (checkedAutomatically && autoCheck && offeredPhases.includes(status.phase)) {
          notifiedVersion = status.availableVersion;
        }
        render();
        queueInstall();
      });
      const current = await invoke("get_update_status");
      version.textContent = current.version;
      status = current.status;
      if (autoCheck && offeredPhases.includes(status.phase)) notifiedVersion = status.availableVersion;
      initialized = true;
      render();
      queueInstall();
      scheduleChecks();
    } catch (details) {
      status = { phase: "error", error: String(details) };
      render();
    }
  }

  render();
  void start();
  return {
    setAutoCheck(enabled) {
      if (autoCheck === enabled) return;
      autoCheck = enabled;
      if (!autoCheck) checkedAutomatically = false;
      scheduleChecks();
      render();
    },
    setUpdatePageVisible(visible) {
      updatePageVisible = visible;
      render();
    },
  };
}
