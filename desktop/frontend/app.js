"use strict";

const ui = Object.fromEntries(Array.from(document.querySelectorAll("[id]"), (node) => [node.id, node]));
const native = window.__TAURI__;
const files = new Map();
const { t } = i18n;
const selectControls = enhanceSelects(document.querySelectorAll("[data-custom-select]"));
const systemTheme = matchMedia("(prefers-color-scheme: dark)");
const settingsTabs = Array.from(ui["settings-tabs"].querySelectorAll('[role="tab"]'));
const views = ["conversion", "history", "settings", "updates"];
const formatNames = { hls: "HLS", mp4: "MP4", webm: "WebM" };
const windowsPaths = /Windows NT/.test(navigator.userAgent);

let preferences;
let loaded = false;
let inspecting = false;
let choosing = false;
let active = null;
let lastBatch = null;
let editing = null;
let settingsDestination = null;
let segmentSeconds = 10;
let pendingPreferences = null;
let savingSettings = false;
let settingsNotice = "";
let settingsNoticeTimer;
let updateControls;
let previewRevision = 0;
let previewTimer;
let previewPending = false;
let currentView = "conversion";
let historyRequest = 0;
let historyTimer;
let historyDeleteTarget = null;
let deletingHistory = false;
let installingUpdate = false;

function invoke(command, args) {
  return native.core.invoke(command, args);
}

function basename(path) {
  return path.split(windowsPaths ? /[\\/]/ : "/").at(-1);
}

function parentPath(path) {
  const slash = path.lastIndexOf("/");
  if (!windowsPaths) return slash < 0 ? "" : path.slice(0, Math.max(1, slash));
  const separator = Math.max(path.lastIndexOf("\\"), slash);
  if (separator < 0) return "";
  return path.slice(0, separator === 2 && path[1] === ":" ? 3 : separator);
}

function pathKey(path) {
  return windowsPaths ? path.replaceAll("/", "\\").toLocaleLowerCase("en-US") : path;
}

function displayName(path) {
  const name = basename(path);
  return /^playlist\.m3u8$/i.test(name) ? `${basename(parentPath(path))}/${name}` : name;
}

function currentSelection() {
  return Array.from(files.values()).filter((item) => item.status !== "done");
}

function requestItems(items) {
  return items.map(outputRequest);
}

function outputRequest({ path, stem, format, zip }) {
  return { path, stem, format, zip };
}

function requestPreviews(items) {
  return items.map((item) => {
    const { bytes, duration, width, height, frameRate, videoBitrate, hasAudio } = item;
    return { ...outputRequest(item), bytes, video: { duration, width, height, frameRate, videoBitrate, hasAudio } };
  });
}

function effectiveOutput(item) {
  return {
    format: item.format ?? preferences.settings.format,
    zip: item.zip ?? preferences.settings.zip,
  };
}

function packagingLabel(zip) {
  return zip ? "ZIP" : t("withoutZip");
}

function showAlert(message) {
  ui["app-alert"].querySelector(".alert-text").textContent = message;
  ui["app-alert"].hidden = false;
}

function showError(message, error) {
  showAlert(`${message}\n${typeof error === "string" ? error : error?.message ?? String(error)}`);
}

function dismissAlert() {
  ui["app-alert"].hidden = true;
}

function sizeUnit(bytes) {
  if (bytes >= 1024 ** 3) return [1024 ** 3, t("gb")];
  if (bytes >= 1024 ** 2) return [1024 ** 2, t("mb")];
  if (bytes >= 1024) return [1024, t("kb")];
  return [1, t("bytes")];
}

function displayDuration(duration) {
  if (!Number.isFinite(duration) || duration <= 0) return "";
  const seconds = Math.round(duration);
  const hours = Math.floor(seconds / 3600);
  const minutes = String(Math.floor(seconds / 60) % 60).padStart(2, "0");
  const remainder = String(seconds % 60).padStart(2, "0");
  return `${hours ? `${hours}:` : ""}${minutes}:${remainder}`;
}

function updateSizeEstimate(item) {
  const band = item.row.querySelector(".size-band");
  const amount = band.querySelector(".size-number");
  const unitLabel = band.querySelector(".size-unit");
  if (!item.estimate) {
    amount.textContent = t(previewPending ? "estimating" : "unknown");
    unitLabel.textContent = "";
    band.removeAttribute("title");
    return;
  }
  const { minimumBytes, maximumBytes } = item.estimate;
  const [divisor, unit] = sizeUnit(maximumBytes);
  const decimal = i18n.formats.decimal;
  const lower = decimal.format(minimumBytes / divisor);
  const upper = decimal.format(maximumBytes / divisor);
  amount.textContent = lower === upper ? lower : t("sizeRange", { lower, upper });
  unitLabel.textContent = unit;
  band.title = t("approximateSize", { size: amount.textContent, unit });
}

function updateRow(item) {
  const row = item.row;
  const outputPath = item.output || item.preview;
  const output = row.querySelector(".output-name");
  const status = row.querySelector(".queue-status");
  const progress = row.querySelector(".queue-progress");
  const error = row.querySelector(".queue-error");
  const { integer, decimal, percent } = i18n.formats;
  row.dataset.status = item.status;
  output.textContent = outputPath ? displayName(outputPath)
    : t(previewPending ? "calculating" : "noOutputName");
  output.title = outputPath || "";
  const { format, zip } = item.completedOptions || effectiveOutput(item);
  row.querySelector(".output-format").textContent = formatNames[format];
  row.querySelector(".output-packaging").textContent = packagingLabel(zip);
  status.textContent = item.status === "running"
    ? t("runningProgress", { percent: percent.format(item.progress / 100) }) : t(`status_${item.status}`);
  const meta = row.querySelector(".file-meta");
  meta.title = t("inputResolution", { width: integer.format(item.width), height: integer.format(item.height) });
  const [sizeScale, unit] = sizeUnit(item.bytes);
  meta.querySelector(".meta-size").textContent = `${decimal.format(item.bytes / sizeScale)} ${unit}`;
  progress.setAttribute("aria-label", t("itemProgress", { name: item.name }));
  row.querySelector(".play-output").hidden = !item.output || !window.playConvertedOutput;
  row.querySelector(".show-file").hidden = !item.output;
  row.querySelector(".remove-file").disabled = active !== null;
  const outputButton = row.querySelector(".row-output-button");
  outputButton.hidden = item.status === "done";
  outputButton.disabled = active !== null;
  progress.hidden = item.status !== "running";
  progress.value = item.progress;
  error.hidden = !item.error;
  error.querySelector(".queue-error-text").textContent = item.error || "";
  updateSizeEstimate(item);
}

function addRow(item) {
  const row = ui["queue-template"].content.firstElementChild.cloneNode(true);
  item.row = row;
  const filename = row.querySelector(".file-name");
  filename.textContent = item.name;
  filename.title = item.path;
  const meta = row.querySelector(".file-meta");
  const duration = displayDuration(item.duration);
  meta.querySelector(".meta-duration").hidden = !duration;
  meta.querySelector(".meta-duration bdi").textContent = duration;
  row.querySelector(".remove-file").addEventListener("click", () => {
    files.delete(item.path);
    row.remove();
    updateChrome();
    schedulePreview();
  });
  row.querySelector(".row-output-button").addEventListener("click", () => editOutput(item));
  row.querySelector(".play-output").addEventListener("click", () => playOutput(item.output));
  row.querySelector(".show-file").addEventListener("click", () => reveal(item.output, "reveal_file"));
  ui["queue-list"].append(row);
  updateRow(item);
}

function updateChrome() {
  const { integer, percent: percentFormat } = i18n.formats;
  const canAdd = loaded && active === null && !inspecting && !choosing && !savingSettings && !installingUpdate;
  const waiting = currentSelection();
  const completed = Array.from(files.values()).filter((item) => item.output);
  const retryOnly = waiting.length > 0 && waiting.every((item) => item.status !== "ready");
  ui["drop-choose"].disabled = !canAdd;
  ui["drop-zone"].setAttribute("aria-disabled", String(!canAdd));
  updateSettingsActions();
  ui["action-bar"].hidden = currentView !== "conversion" && active === null;
  ui["clear-files"].disabled = files.size === 0 || active !== null || inspecting || installingUpdate;
  ui["start-batch"].disabled = !canAdd || waiting.length === 0 || previewPending;
  const startLabel = t(retryOnly ? "retry" : "startConversion");
  ui["start-batch-label"].textContent = startLabel;
  ui["start-batch"].firstElementChild.className = `icon icon-${retryOnly ? "refresh" : "play"}`;
  ui["open-output"].hidden = completed.length === 0;
  ui["cancel-batch"].hidden = active === null;
  ui["cancel-batch"].disabled = Boolean(active?.cancelling);
  const stopLabel = t(active?.cancelling ? "stopping" : "stopConversion");
  ui["cancel-batch"].setAttribute("aria-label", stopLabel);
  ui["cancel-batch"].title = stopLabel;
  ui["file-count"].textContent = integer.format(files.size);
  ui["empty-queue"].hidden = files.size > 0;
  ui["queue-columns"].hidden = files.size === 0;
  ui["queue-scroll"].hidden = files.size === 0;
  ui["batch-indicator"].classList.toggle("is-busy", active !== null || inspecting);

  let title = t("readyForVideos");
  let caption = t("startHint");
  ui["batch-progress"].hidden = active === null;
  if (active) {
    const percent = Math.floor(active.items.reduce((sum, item) => sum + item.progress, 0) / active.items.length);
    const done = active.items.filter((item) => item.status === "done").length;
    ui["batch-progress"].value = percent;
    title = active.cancelling ? t("stoppingQueue") : t("runningProgress", { percent: percentFormat.format(percent / 100) });
    caption = t("batchCount", { done: integer.format(done), total: integer.format(active.items.length) });
  } else if (inspecting) {
    title = t("inspectingFiles");
    caption = t("inspectingHint");
  } else if (lastBatch) {
    const { done, errors, cancelled } = lastBatch;
    title = t(cancelled > 0 ? "queueStopped" : "batchFinished");
    const parts = [t("outputsReady", { count: integer.format(done) })];
    if (errors > 0) parts.push(t("errorsCount", { count: integer.format(errors) }));
    if (cancelled > 0) parts.push(t("stoppedCount", { count: integer.format(cancelled) }));
    caption = parts.join(t("listSeparator"));
  } else if (waiting.length > 0) {
    title = t(waiting.length === 1 ? "videoReady" : "videosReady", { count: integer.format(waiting.length) });
    caption = t("reviewOutputs");
  }
  ui["status-title"].textContent = title;
  ui["status-caption"].textContent = caption;
}

function applyTheme() {
  const theme = preferences?.theme ?? "system";
  document.documentElement.dataset.theme = theme === "system" ? (systemTheme.matches ? "dark" : "light") : theme;
}

function renderPreferences() {
  const { settings, finglish, outputDirectory, language, theme, autoCheckUpdates } = preferences;
  ui.language.value = language;
  ui.theme.value = theme;
  ui.format.value = settings.format;
  ui["zip-output"].checked = settings.zip;
  ui.quality.value = settings.quality;
  ui.resolution.value = settings.maxWidth ? `width-${settings.maxWidth}` : settings.maxHeight ?? "";
  segmentSeconds = settings.segmentSeconds;
  ui["segment-seconds"].value = segmentSeconds;
  ui.encrypt.checked = settings.encrypt;
  ui.finglish.checked = finglish;
  ui["auto-check-updates"].checked = autoCheckUpdates;
  ui["updates-auto-check"].checked = autoCheckUpdates;
  settingsDestination = outputDirectory;
  applyCommittedPreferences();
}

function applyCommittedPreferences() {
  const { settings, language, autoCheckUpdates } = preferences;
  applyTheme();
  i18n.setLanguage(language);
  ui["row-format"].options[0].textContent = t("useDefaultValue", { value: formatNames[settings.format] });
  ui["row-zip"].options[0].textContent = t("useDefaultValue", { value: packagingLabel(settings.zip) });
  selectControls.sync();
  renderSettingsDetails();
  updateControls?.setAutoCheck(autoCheckUpdates);
}

function renderSettingsDetails() {
  const format = ui.format.value;
  ui["format-help"].textContent = t(`format_${format}`);
  const segment = ui["segment-seconds"];
  ui["segment-minus"].disabled = segment.valueAsNumber <= Number(segment.min);
  ui["segment-plus"].disabled = segment.valueAsNumber >= Number(segment.max);
  if (segment.validity.valid) {
    segment.removeAttribute("aria-invalid");
    ui["segment-error"].hidden = true;
  }
  const destination = ui["destination-path"];
  destination.textContent = settingsDestination || t("besideInputs");
  destination.title = settingsDestination || "";
  ui["reset-destination"].hidden = !settingsDestination;
  const folder = format === "hls" ? "output_hls" : "output_video";
  ui["destination-help"].textContent = settingsDestination ? t("customDestination") : t("defaultDestination", { folder });
}

function readSettingsForm() {
  const resolution = ui.resolution.value;
  const maxWidth = resolution === "width-1024" ? 1024 : null;
  return {
    ...preferences,
    language: ui.language.value,
    theme: ui.theme.value,
    autoCheckUpdates: ui["auto-check-updates"].checked,
    outputDirectory: settingsDestination,
    finglish: ui.finglish.checked,
    settings: {
      ...preferences.settings,
      format: ui.format.value,
      quality: ui.quality.value,
      zip: ui["zip-output"].checked,
      maxWidth,
      maxHeight: maxWidth ? null : Number(resolution) || null,
      segmentSeconds,
      encrypt: ui.encrypt.checked,
    },
  };
}

function outputSettingsChanged(draft) {
  return draft.outputDirectory !== preferences.outputDirectory || draft.finglish !== preferences.finglish
    || Object.entries(draft.settings).some(([key, value]) => value !== preferences.settings[key]);
}

function appSettingsChanged(draft) {
  return draft.language !== preferences.language || draft.theme !== preferences.theme
    || draft.autoCheckUpdates !== preferences.autoCheckUpdates;
}

function updateSettingsActions() {
  const disabled = !loaded || active !== null || installingUpdate;
  ui["settings-controls"].disabled = disabled;
  ui["updates-auto-check"].disabled = disabled;
  if (disabled) selectControls.close();
  const status = ui["settings-status"];
  const key = savingSettings ? "savingSettings" : settingsNotice;
  const message = key ? t(key) : "";
  if (status.textContent !== message) status.textContent = message;
  status.dataset.state = settingsNotice;
}

function settingsChanged() {
  if (!loaded || active || installingUpdate) return;
  const segment = ui["segment-seconds"];
  if (segment.validity.valid) {
    segmentSeconds = segment.valueAsNumber;
  } else {
    segment.setAttribute("aria-invalid", "true");
    ui["segment-error"].hidden = false;
  }
  ui["updates-auto-check"].checked = ui["auto-check-updates"].checked;
  const draft = readSettingsForm();
  renderSettingsDetails();
  if (!savingSettings && !outputSettingsChanged(draft) && !appSettingsChanged(draft)) return;
  pendingPreferences = draft;
  if (!savingSettings) void saveSettings();
}

function showSettingsTab(selected) {
  selectControls.close();
  for (const tab of settingsTabs) {
    const active = tab === selected;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
    ui[tab.getAttribute("aria-controls")].hidden = !active;
  }
  ui["settings-scroll"].scrollTop = 0;
}

async function saveSettings() {
  let refreshPreview = false;
  if (settingsNotice === "savePreferencesError") dismissAlert();
  savingSettings = true;
  settingsNotice = "";
  clearTimeout(settingsNoticeTimer);
  updateChrome();
  try {
    while (pendingPreferences) {
      const snapshot = pendingPreferences;
      pendingPreferences = null;
      const affectsOutput = outputSettingsChanged(snapshot);
      if (!affectsOutput && !appSettingsChanged(snapshot)) continue;
      try {
        await invoke("save_preferences", { preferences: snapshot });
      } catch (error) {
        if (pendingPreferences) continue;
        settingsNotice = "savePreferencesError";
        renderPreferences();
        showError(t("savePreferencesError"), error);
        break;
      }
      preferences = snapshot;
      refreshPreview ||= affectsOutput;
      applyCommittedPreferences();
      settingsNotice = "settingsSaved";
    }
  } finally {
    savingSettings = false;
    if (settingsNotice === "settingsSaved") {
      settingsNoticeTimer = setTimeout(() => {
        settingsNotice = "";
        updateSettingsActions();
      }, 2200);
    }
    if (refreshPreview) schedulePreview();
    else updateChrome();
  }
}

function schedulePreview() {
  clearTimeout(previewTimer);
  const revision = ++previewRevision;
  const items = currentSelection();
  previewPending = items.length > 0 && active === null;
  updateChrome();
  if (!previewPending) return;
  for (const item of items) {
    item.preview = null;
    item.estimate = null;
    updateRow(item);
  }
  previewTimer = setTimeout(async () => {
    try {
      const outputs = await invoke("preview_outputs", { items: requestPreviews(items), preferences });
      if (revision !== previewRevision || active) return;
      for (const [index, item] of items.entries()) {
        item.preview = outputs[index].path;
        item.estimate = outputs[index].estimate;
        updateRow(item);
      }
    } catch (error) {
      if (revision === previewRevision) showError(t("previewError"), error);
    } finally {
      if (revision === previewRevision) {
        previewPending = false;
        for (const item of items) updateRow(item);
        updateChrome();
      }
    }
  }, 90);
}

async function addFiles(paths) {
  if (!loaded || active || inspecting || savingSettings || installingUpdate || !paths?.length) return;
  const existing = new Set(Array.from(files.keys(), pathKey));
  const unique = [];
  for (const path of paths) {
    const key = pathKey(path);
    if (existing.has(key)) continue;
    existing.add(key);
    unique.push(path);
  }
  if (!unique.length) return;

  inspecting = true;
  dismissAlert();
  updateChrome();
  try {
    const { items, errors } = await invoke("inspect_files", { paths: unique });
    if (items.length) lastBatch = null;
    for (const metadata of items) {
      if (files.has(metadata.path)) continue;
      const item = { ...metadata, stem: null, format: null, zip: null, status: "ready", progress: 0 };
      files.set(item.path, item);
      addRow(item);
    }
    if (errors.length) {
      const reasons = errors.map(({ path, error }) => `\u2068${basename(path)}\u2069 − ${error}`);
      showAlert(`${t("someFilesError")}\n${reasons.join("\n")}`);
    }
  } catch (error) {
    showError(t("inspectError"), error);
  } finally {
    inspecting = false;
    updateChrome();
    schedulePreview();
  }
}

async function chooseFiles() {
  if (choosing || inspecting || active || savingSettings || installingUpdate) return;
  choosing = true;
  updateChrome();
  try {
    await addFiles(await invoke("choose_files"));
  } catch (error) {
    showError(t("fileDialogError"), error);
  } finally {
    choosing = false;
    updateChrome();
  }
}

async function chooseDestination() {
  if (!loaded || choosing || active || savingSettings || installingUpdate) return;
  choosing = true;
  updateChrome();
  try {
    const outputDirectory = await invoke("choose_output_directory");
    if (outputDirectory) {
      settingsDestination = outputDirectory;
      settingsChanged();
    }
  } catch (error) {
    showError(t("folderDialogError"), error);
  } finally {
    choosing = false;
    updateChrome();
  }
}

function editOutput(item) {
  editing = item;
  ui["rename-original"].textContent = item.name;
  ui["rename-original"].title = item.name;
  ui["rename-input"].value = item.stem || "";
  ui["row-format"].value = item.format || "";
  ui["row-zip"].value = item.zip === null ? "" : item.zip ? "zip" : "direct";
  selectControls.sync();
  const outputPath = item.preview;
  if (outputPath) {
    const name = basename(outputPath);
    ui["rename-input"].placeholder = /^playlist\.m3u8$/i.test(name)
      ? basename(parentPath(outputPath)) : name.replace(/\.[^.]*$/, "");
  } else {
    ui["rename-input"].placeholder = item.name.replace(/\.[^.]*$/, "");
  }
  ui["rename-dialog"].showModal();
  ui["rename-body"].scrollTop = 0;
  ui["rename-input"].focus({ preventScroll: true });
}

function applyOutput() {
  if (!editing) return;
  editing.stem = ui["rename-input"].value.trim() || null;
  editing.format = ui["row-format"].value || null;
  const zip = ui["row-zip"].value;
  editing.zip = zip === "" ? null : zip === "zip";
  ui["rename-dialog"].close();
  schedulePreview();
}

async function reveal(path, command) {
  if (!path) return;
  try {
    await invoke(command, { path });
  } catch (error) {
    showError(t("explorerError"), error);
  }
}

async function playOutput(path) {
  try {
    await window.playConvertedOutput(path);
  } catch (error) {
    showError(t("playOutputError"), error);
  }
}

function renderHistory(entries) {
  const { day: dayFormat, time: timeFormat, integer } = i18n.formats;
  const groups = document.createDocumentFragment();
  let currentDay;
  let list;
  for (const item of entries) {
    const time = new Date(item.finishedAt);
    const validTime = Number.isFinite(time.getTime());
    const day = validTime ? dayFormat.format(time) : t("unknownHistoryTime");
    if (day !== currentDay) {
      currentDay = day;
      const group = document.createElement("section");
      group.className = "history-group";
      const heading = document.createElement("h2");
      heading.textContent = day;
      list = document.createElement("ul");
      group.append(heading, list);
      groups.append(group);
    }
    const row = ui["history-template"].content.firstElementChild.cloneNode(true);
    row.dataset.status = item.status;
    const input = row.querySelector(".file-name");
    input.textContent = basename(item.source);
    input.title = item.source;
    const output = row.querySelector(".history-output");
    if (item.output) {
      output.textContent = displayName(item.output);
      output.title = item.output;
      output.hidden = false;
      const play = row.querySelector(".history-play");
      const revealFile = row.querySelector(".history-show");
      play.hidden = false;
      revealFile.hidden = false;
      play.addEventListener("click", () => playOutput(item.output));
      revealFile.addEventListener("click", () => reveal(item.output, "reveal_file"));
    }
    row.querySelector(".history-remove").addEventListener("click", () => confirmHistoryDelete(item.id));
    const meta = row.querySelector(".history-meta");
    const format = document.createElement("bdi");
    format.textContent = formatNames[item.settings.format];
    const quality = document.createElement("span");
    quality.textContent = t(`quality_${item.settings.quality}`);
    const packaging = document.createElement("span");
    packaging.textContent = packagingLabel(item.output ? /\.zip$/i.test(item.output) : item.settings.zip);
    meta.append(format, packaging, quality);
    row.querySelector(".queue-status").textContent = t(`status_${item.status}`);
    if (validTime) {
      const stamp = row.querySelector("time");
      stamp.dateTime = time.toISOString();
      stamp.textContent = timeFormat.format(time);
    }
    if (item.error) {
      const error = row.querySelector(".history-error");
      error.hidden = false;
      error.querySelector(".queue-error-text").textContent = item.error;
    }
    list.append(row);
  }
  ui["history-list"].replaceChildren(groups);
  ui["history-count"].textContent = t("historyCount", { count: integer.format(entries.length) });
  ui["history-count"].hidden = entries.length === 0;
  ui["history-clear"].hidden = entries.length === 0;
  ui["history-empty"].hidden = entries.length > 0;
  ui["history-state-title"].textContent = t("emptyHistory");
  ui["history-state-detail"].textContent = t("emptyHistoryHelp");
  ui["history-convert"].hidden = false;
}

async function refreshHistory() {
  const request = ++historyRequest;
  const list = ui["history-list"];
  list.setAttribute("aria-busy", "true");
  try {
    const entries = await invoke("get_history");
    if (request === historyRequest) renderHistory(entries);
  } catch (error) {
    if (request !== historyRequest) return;
    if (!list.childElementCount) {
      ui["history-clear"].hidden = true;
      ui["history-empty"].hidden = false;
      ui["history-state-title"].textContent = t("historyLoadFailed");
      ui["history-state-detail"].textContent = t("historyTryAgain");
      ui["history-convert"].hidden = true;
    }
    showError(t("readHistoryError"), error);
  } finally {
    if (request === historyRequest) list.setAttribute("aria-busy", "false");
  }
}

function historyChanged({ payload }) {
  if (payload) showError(t("writeHistoryError"), payload);
  if (currentView !== "history") return;
  clearTimeout(historyTimer);
  historyTimer = setTimeout(refreshHistory, 120);
}

function confirmHistoryDelete(id) {
  if (deletingHistory || installingUpdate) return;
  const dialog = ui["history-delete-dialog"];
  historyDeleteTarget = id;
  ui["history-delete-title"].textContent = t(id === null ? "confirmClearHistory" : "confirmRemoveHistory");
  dialog.returnValue = "cancel";
  dialog.showModal();
}

async function deleteHistory(id) {
  deletingHistory = true;
  ui["history-clear"].disabled = true;
  try {
    await invoke("delete_history", { id });
  } catch (error) {
    showError(t("deleteHistoryError"), error);
  } finally {
    deletingHistory = false;
    ui["history-clear"].disabled = false;
    if (currentView === "history") await refreshHistory();
  }
}

function showView(view) {
  currentView = view;
  selectControls.close();
  ui["drop-zone"].classList.remove("drag-active");
  for (const name of views) {
    ui[`${name}-view`].hidden = name !== view;
    if (name === view) ui[`${name}-nav`].setAttribute("aria-current", "page");
    else ui[`${name}-nav`].removeAttribute("aria-current");
  }
  updateControls?.setUpdatePageVisible(view === "updates");
  updateChrome();
  if (view === "history") void refreshHistory();
}

async function startBatch() {
  if (active || choosing || inspecting || previewPending || savingSettings || installingUpdate) return;
  const items = currentSelection();
  if (!items.length) return;
  dismissAlert();
  ++previewRevision;
  clearTimeout(previewTimer);
  const previous = items.map(({ status, progress, error }) => ({ status, progress, error }));
  const batch = { items, cancelling: false };
  active = batch;
  lastBatch = null;
  for (const item of items) Object.assign(item, { status: "queued", progress: 0, error: null });
  for (const item of files.values()) updateRow(item);
  updateChrome();

  try {
    await invoke("start_batch", { items: requestItems(items), preferences });
  } catch (error) {
    if (active !== batch) return;
    active = null;
    for (const [index, item] of items.entries()) Object.assign(item, previous[index]);
    for (const item of files.values()) updateRow(item);
    updateChrome();
    showError(t("startError"), error);
    if (items.some((item) => !item.preview)) schedulePreview();
  }
}

async function cancelBatch() {
  if (!active || active.cancelling) return;
  const batch = active;
  batch.cancelling = true;
  updateChrome();
  try {
    await invoke("cancel_batch");
  } catch (error) {
    if (active === batch) {
      batch.cancelling = false;
      updateChrome();
      showError(t("stopError"), error);
    }
  }
}

function jobUpdate({ payload }) {
  const item = files.get(payload.path);
  if (!active || !item || !active.items.includes(item)) return;
  item.status = payload.status;
  item.progress = payload.progress ?? 0;
  item.output = payload.output || null;
  item.error = payload.error || null;
  if (item.status === "done") item.completedOptions = effectiveOutput(item);
  updateRow(item);
  updateChrome();
}

function batchFinished() {
  if (!active) return;
  for (const item of active.items) {
    if (item.status === "queued" || item.status === "running") {
      item.status = active.cancelling ? "cancelled" : "error";
      item.error = active.cancelling ? null : t("missingFinalStatus");
    }
  }
  lastBatch = {
    done: active.items.filter((item) => item.status === "done").length,
    errors: active.items.filter((item) => item.status === "error").length,
    cancelled: active.items.filter((item) => item.status === "cancelled").length,
  };
  active = null;
  for (const item of files.values()) updateRow(item);
  updateChrome();
  if (lastBatch.done > 0 || currentSelection().some((item) => !item.preview)) schedulePreview();
}

function handleDrop({ payload }) {
  const available = currentView === "conversion" && loaded && !active && !inspecting && !choosing && !savingSettings && !installingUpdate;
  ui["drop-zone"].classList.toggle("drag-active", available && (payload.type === "enter" || payload.type === "over"));
  if (available && payload.type === "drop") void addFiles(payload.paths);
}

function attachControls() {
  for (const view of views) ui[`${view}-nav`].addEventListener("click", () => showView(view));
  systemTheme.addEventListener("change", applyTheme);
  document.addEventListener("language-changed", () => {
    for (const item of files.values()) updateRow(item);
    dismissAlert();
    updateChrome();
  });
  ui["history-clear"].addEventListener("click", () => confirmHistoryDelete(null));
  ui["history-delete-dialog"].addEventListener("close", ({ target }) => {
    if (target.returnValue === "delete") void deleteHistory(historyDeleteTarget);
    historyDeleteTarget = null;
  });
  ui["history-convert"].addEventListener("click", () => {
    showView("conversion");
    (ui["drop-choose"].disabled ? ui["conversion-nav"] : ui["drop-choose"]).focus();
  });
  ui["dismiss-alert"].addEventListener("click", dismissAlert);
  ui["drop-choose"].addEventListener("click", chooseFiles);
  for (const tab of settingsTabs) tab.addEventListener("click", () => showSettingsTab(tab));
  ui["settings-tabs"].addEventListener("keydown", (event) => {
    const current = settingsTabs.indexOf(event.target);
    if (current === -1) return;
    let next;
    switch (event.key) {
      case "ArrowLeft":
      case "ArrowRight": next = 1 - current; break;
      case "Home": next = 0; break;
      case "End": next = settingsTabs.length - 1; break;
      default: return;
    }
    event.preventDefault();
    showSettingsTab(settingsTabs[next]);
    settingsTabs[next].focus();
  });
  ui["settings-controls"].addEventListener("change", settingsChanged);
  ui["segment-seconds"].addEventListener("input", renderSettingsDetails);
  ui["segment-seconds"].addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) settingsChanged();
  });
  ui["updates-auto-check"].addEventListener("change", ({ target }) => {
    ui["auto-check-updates"].checked = target.checked;
    settingsChanged();
  });
  ui["choose-destination"].addEventListener("click", chooseDestination);
  ui["reset-destination"].addEventListener("click", () => {
    settingsDestination = null;
    settingsChanged();
    ui["choose-destination"].focus({ preventScroll: true });
  });
  for (const [id, direction] of [["segment-minus", -1], ["segment-plus", 1]]) {
    ui[id].addEventListener("click", () => {
      const input = ui["segment-seconds"];
      const current = input.valueAsNumber;
      const seconds = Number.isFinite(current) ? current : preferences.settings.segmentSeconds;
      input.value = Math.max(Number(input.min), Math.min(Number(input.max), Math.round(seconds) + direction));
      settingsChanged();
    });
  }
  ui["clear-files"].addEventListener("click", () => {
    files.clear();
    lastBatch = null;
    ui["queue-list"].replaceChildren();
    updateChrome();
    schedulePreview();
  });
  ui["start-batch"].addEventListener("click", startBatch);
  ui["cancel-batch"].addEventListener("click", cancelBatch);
  ui["open-output"].addEventListener("click", () => {
    const item = Array.from(files.values()).findLast((file) => file.output);
    if (item) void reveal(parentPath(item.output), "open_folder");
  });
  ui["close-rename"].addEventListener("click", () => ui["rename-dialog"].close());
  ui["rename-dialog"].addEventListener("close", () => {
    selectControls.close();
    editing = null;
  });
  ui["reset-rename"].addEventListener("click", () => {
    ui["rename-input"].value = "";
    ui["rename-input"].focus();
  });
  ui["rename-form"].addEventListener("submit", (event) => {
    event.preventDefault();
    applyOutput();
  });
}

async function initialize() {
  applyTheme();
  const localIcon = new Image();
  localIcon.addEventListener("load", () => document.documentElement.classList.remove("text-actions"), { once: true });
  localIcon.src = "vendor/iconly/video.png";
  attachControls();
  try {
    const [saved] = await Promise.all([
      invoke("get_preferences"),
      native.event.listen("job-update", jobUpdate),
      native.event.listen("batch-finished", batchFinished),
      native.event.listen("history-changed", historyChanged),
      native.webview.getCurrentWebview().onDragDropEvent(handleDrop),
    ]);
    preferences = saved;
    renderPreferences();
    loaded = true;
    updateChrome();
    updateControls = initializeUpdates({
      invoke,
      listen: native.event.listen,
      autoCheck: preferences.autoCheckUpdates,
      onOpenUpdate: () => {
        showView("updates");
        ui["updates-nav"].focus({ preventScroll: true });
      },
      canInstall: () => !active && !inspecting && !choosing && !editing && !deletingHistory && !savingSettings
        && !ui["history-delete-dialog"].open && !currentSelection().length && !window.isOutputPlaybackBusy(),
      onInstalling: (value) => { installingUpdate = value; updateChrome(); },
    });
    updateControls.setUpdatePageVisible(currentView === "updates");
  } catch (error) {
    showError(t("engineConnectionError"), error);
  }
}

void initialize();
