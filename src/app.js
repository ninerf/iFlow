const $ = (id) => document.getElementById(id),
  token = location.hash.slice(1),
  host = window.chrome?.webview;
const native = (m) => host?.postMessage(m);
const icons = {
  grid: "M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z",
  panel: "M3 5h18v14H3z M10 5v14",
  phone: "M7 2h10q2 0 2 2v16q0 2-2 2H7q-2 0-2-2V4q0-2 2-2 M10 5h4 M11 19h2",
  pulse: "M2 12h5l3-7 4 14 3-7h5",
  sun: "M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0 M12 2v3 M12 19v3 M2 12h3 M19 12h3 M5 5l2 2 M17 17l2 2 M5 19l2-2 M17 7l2-2",
  help: "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0 M9 9a3 3 0 1 1 4 3q-1 0-1 2 M12 17v.2",
  moon: "M20 15A9 9 0 0 1 9 4a9 9 0 1 0 11 11Z",
  star: "M12 2l3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1z",
  plus: "M4 12h16 M12 4v16",
  folder: "M3 5h7l2 3h9v12H3z",
  drive: "M3 14L6 5h12l3 9v5H3z M3 14h18 M16 17h1",
  sort: "M3 6h18 M3 12h12 M3 18h6",
  arrow: "M5 12h14 M13 6l6 6-6 6",
  video: "M2 5h14v14H2z M16 10l6-4v12l-6-4z",
  file: "M5 2h9l5 5v15H5z M14 2v6h5 M9 13h6 M9 17h6",
  mic: "M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z M5 11a7 7 0 0 0 14 0 M12 18v4",
  image: "M3 4h18v16H3z M3 16l6-6 5 5 3-3 4 4 M16 8h1",
};
const icon = (k) =>
  '<svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round"><path d="' +
  icons[k] +
  '"/></svg>';
document
  .querySelectorAll("[data-icon]")
  .forEach((x) => x.insertAdjacentHTML("afterbegin", icon(x.dataset.icon)));
document.querySelectorAll("[data-arrow]").forEach((x) => (x.outerHTML = icon("arrow")));
document.querySelectorAll("header,.logo,.traffic").forEach(
  (el) =>
    (el.onmousedown = (e) => {
      if (e.button === 0 && !e.target.closest("button")) native("drag");
    }),
);
const esc = (v) => String(v ?? "").replace(/[&<>"']/g, (c) => "&#" + c.charCodeAt(0) + ";");
const size = (n) =>
  n >= 1e9
    ? (n / 1e9).toFixed(2) + " GB"
    : n >= 1e6
      ? (n / 1e6).toFixed(1) + " MB"
      : n >= 1e3
        ? (n / 1e3).toFixed(1) + " KB"
        : n + " B";
const sources = [
  ["Blackmagic Camera", "com.blackmagic-design.DaVinciCamera", "/Documents/Media", "video"],
  ["Camera roll", "", "/DCIM", "image"],
  ["App files", "", "/Documents", "grid"],
  ["Voice memos", "", "/Recordings", "mic"],
  ["Books", "", "/Books", "file"],
  ["Media folders", "", "/", "folder"],
];
let lastRenderedName = "",
  device = null,
  files = null,
  config = null,
  dest = "",
  busy = false,
  paused = false,
  filter = 0,
  page = 0,
  reverse = false,
  last = {},
  logText = "",
  scanning = false;
const say = (s) => ($("msg").textContent = s);
async function api(action, v = {}) {
  const r = await fetch("/" + action, {
    method: "POST",
    headers: { "X-iFlow": token },
    body: JSON.stringify(v),
  });
  if (!r.ok) throw Error("Reopen iFlow to reconnect.");
  const j = await r.json();
  if (j.error) throw Error(j.error);
  return j;
}
window.onunhandledrejection = (e) => say(e.reason.message);
function modal(title, content) {
  $("sheetTitle").textContent = title;
  $("body").innerHTML = content;
  if (!$("sheet").open) $("sheet").showModal();
}
function theme(value) {
  document.documentElement.classList.toggle(
    "light",
    value ? value === "light" : !document.documentElement.classList.contains("light"),
  );
  native(document.documentElement.classList.contains("light") ? "light" : "dark");
}
host?.addEventListener("message", (e) => {
  let m = e.data;
  if (m.startsWith("folder:")) {
    dest = m.slice(7);
    $("destination").textContent = dest;
    $("destination").title = dest;
    update();
  }
  if (m.startsWith("theme:")) theme(m.slice(6));
  if (m === "saved") $("export").textContent = "Exported";
});
native("theme");
function folder() {
  if (busy) return say("The current destination is locked during transfer.");
  native("folder");
}
function library() {
  if (busy) return activity();
  files = null;
  filter = page = 0;
  $("heading").textContent = $("crumb").textContent = "All transfers";
  $("sub").textContent = "Import files from your Apple device and verify every copy.";
  $("title").textContent = "Transfer library";
  $("search").value = "";
  $("src").textContent = "Choose source";
  $("root").textContent = "Camera roll or shared app files";
  render();
}
function choose(i) {
  if (busy) return activity();
  modal(
    "New transfer",
    '<label>Source</label><select id="source" onchange="setSource(this.selectedIndex)">' +
      sources.map((x) => "<option>" + x[0] + "</option>").join("") +
      '</select><div id="appwrap"><label>App bundle ID</label><input id="bundle" placeholder="com.example.app"></div><label>Folder on device</label><input id="path"><label><input id="unique" checked type="checkbox"> Save one copy of matching files in the same folder</label><p id="scanNote">Only folders shared by the device are available. Scans include subfolders.</p><div class=row><span class=grow></span><button class=primary id="scan" onclick="scan()">Scan files</button></div>',
  );
  setSource(i);
}
function setSource(i) {
  $("source").selectedIndex = i;
  $("appwrap").hidden = i !== 2;
  $("bundle").value = sources[i][1];
  $("path").value = sources[i][2];
}
async function scan() {
  if (scanning) return;
  let i = $("source").selectedIndex,
    v = { app: $("bundle").value.trim(), root: $("path").value.trim(), index: i };
  if (i === 2 && !v.app) return ($("scanNote").textContent = "Enter the app’s bundle ID.");
  scanning = true;
  $("scan").disabled = true;
  $("scanNote").textContent = "Reading files…";
  say("Scanning " + sources[i][0] + "…");
  try {
    const data = await api("scan", v);
    config = { ...v, device: data.device, unique: $("unique").checked };
    files = data.items.sort((a, b) => a.path.localeCompare(b.path));
    page = filter = 0;
    $("sheet").close();
    $("search").value = "";
    $("heading").textContent = $("crumb").textContent = $("src").textContent = sources[i][0];
    $("root").textContent = v.root;
    $("sub").textContent = "Select files to import. Originals stay on your device.";
    $("title").textContent = "Files on device";
    render();
    say("Select files and choose a destination.");
  } catch (e) {
    say(e.message);
    if ($("scanNote")) $("scanNote").textContent = e.message;
  } finally {
    scanning = false;
    if ($("scan")) $("scan").disabled = false;
  }
}
function update() {
  const a = files?.filter((x) => x.checked) || [];
  $("import").hidden = !files;
  $("brand").hidden = !!files;
  $("import").disabled = !a.length || busy;
  $("import").textContent = dest
    ? "Transfer " + a.length + " · " + size(a.reduce((n, x) => n + x.size, 0))
    : "Choose destination";
  $("new").disabled = busy;
  document.querySelectorAll("#table input[type=checkbox]").forEach((x) => (x.disabled = busy));
}
function render() {
  const tabs = files ? ["All files", "Selected", "Empty"] : ["View all", "Media", "Apps"];
  $("tabs").innerHTML = tabs
    .map(
      (x, i) =>
        '<button class="' +
        (filter === i ? "active" : "") +
        '" onclick="filter=' +
        i +
        ';page=0;render()">' +
        x +
        "</button>",
    )
    .join("");
  const q = $("search").value.toLowerCase(),
    rows = (files || sources)
      .map((x, i) => ({ x, i }))
      .filter(
        ({ x, i }) =>
          (files ? x.path : x[0]).toLowerCase().includes(q) &&
          (!filter ||
            (files
              ? filter === 1
                ? x.checked
                : !x.size
              : filter === 1
                ? i !== 0 && i !== 2
                : i === 0 || i === 2)),
      );
  if (reverse) rows.reverse();
  page = Math.min(Math.max(0, page), Math.max(0, Math.ceil(rows.length / 6) - 1));
  $("count").textContent = rows.length + (files ? " files" : " sources");
  let html =
    "<div class=head><span>" +
    (files ? "File name" : "Source") +
    "</span><span>" +
    (files ? "Size" : "Category") +
    "</span><span>" +
    (files ? "Type" : "Access") +
    "</span><span>" +
    (files ? "Status" : "Action") +
    "</span>" +
    (files ? '<input aria-label="Select filtered files" type=checkbox id=selectall>' : "") +
    "</div>";
  for (const { x, i } of rows.slice(page * 6, page * 6 + 6)) {
    const name = files ? x.path.split("/").pop() : x[0],
      sub = files ? x.path.slice(0, -name.length) : i === 2 ? "Shared documents" : x[2],
      kind = files ? name.split(".").pop().toUpperCase() : "";
    html +=
      '<div class=entry role=button tabindex=0 data-id="' +
      i +
      '"><span class=row><i class=tile>' +
      icon(files ? (/MOV|MP4/.test(kind) ? "video" : "file") : x[3]) +
      '</i><span class=grow title="' +
      esc(name) +
      '"><b>' +
      esc(name) +
      "</b><small>" +
      esc(sub) +
      "</small></span></span><span>" +
      (files ? size(x.size) : i === 0 || i === 2 ? "Application" : "Media") +
      '</span><span class="clip muted">' +
      (files ? esc(kind) : i === 0 || i === 2 ? "File sharing" : "Device") +
      '</span><span class=row><i class="dot ' +
      (files && x.size ? "ok" : "") +
      '"></i>' +
      (files
        ? x.path === config.root.replace(/\/$/, "") + "/" + last.name && busy
          ? "Active"
          : x.size
            ? "Ready"
            : "Empty"
        : "Browse") +
      "</span>" +
      (files
        ? '<input type=checkbox aria-label="Select file" ' + (x.checked ? "checked" : "") + ">"
        : icon("arrow")) +
      "</div>";
  }
  $("table").innerHTML =
    html + (rows.length ? "" : '<p style="padding:28px">No files or sources match this view.</p>');
  if (files) {
    $("selectall").checked = !!rows.length && rows.every(({ x }) => x.checked);
    $("selectall").onchange = (e) => {
      if (busy) return;
      rows.forEach(({ x }) => (x.checked = e.target.checked));
      render();
    };
  }
  document.querySelectorAll(".entry").forEach((el) => {
    el.onclick = () => {
      let i = +el.dataset.id;
      if (!files) return choose(i);
      if (busy) return;
      files[i].checked = !files[i].checked;
      render();
    };
    el.onkeydown = (e) => {
      if (e.target === el && ["Enter", " "].includes(e.key)) {
        e.preventDefault();
        el.click();
      }
    };
  });
  $("shown").textContent =
    "Showing " +
    Math.max(0, Math.min(rows.length - page * 6, 6)) +
    " of " +
    rows.length +
    (files ? " files" : " sources");
  $("page").textContent = page + 1;
  $("back").hidden = page === 0;
  $("next").hidden = (page + 1) * 6 >= rows.length;
  update();
}
async function start() {
  if (!dest) return folder();
  let items = files.filter((x) => x.checked);
  if (!items.length || busy) return;
  busy = true;
  update();
  try {
    await api("start", { ...config, dest, items, info: device });
    native("busy");
    say("Closing the window minimizes iFlow while copying.");
  } catch (e) {
    busy = false;
    update();
    say(e.message);
  }
}
async function pauseJob() {
  paused = !paused;
  await api("pause", { pause: paused });
  $("pause").textContent = paused ? "Resume" : "Pause";
}
async function dismiss() {
  await api("clear");
  $("job").hidden = true;
  say("Job dismissed. Partial files kept for resuming.");
}
function activity() {
  modal(
    "Activity",
    "<p>" +
      esc(last.phase || "Ready") +
      "</p><p>" +
      esc(last.message || last.name || "No transfer running. Choose a source to start.") +
      "</p><p>" +
      esc(last.done || 0) +
      " files verified in this job.</p>",
  );
}
async function deviceInfo() {
  modal("Apple device", "<p>Checking connection…</p>");
  if (!busy) await refresh();
  if ($("sheetTitle").textContent !== "Apple device") return;
  $("body").innerHTML = device
    ? ["name", "class", "product", "model", "version"]
        .map(
          (k, i) =>
            "<div class=row><span class=grow>" +
            ["Name", "Device", "Product identifier", "Model number", "Software version"][i] +
            "</span><b>" +
            esc(device[k] || "—") +
            "</b></div>",
        )
        .join("")
    : '<p>Connect an unlocked iPhone or iPad by USB. Use Apple Devices to trust this PC once if needed.</p><div class=row><button onclick="deviceInfo()">Refresh</button></div>';
}
async function refresh() {
  try {
    device = await api("info");
  } catch {
    device = null;
  }
  $("device").textContent = device?.name || "Apple device";
  $("model").textContent = device
    ? [device.product, device.class === "iPad" ? "iPadOS" : "iOS", device.version]
        .join(" · ")
        .replace("OS · ", "OS ")
    : "Connect and unlock to view details";
  $("connection").textContent = device ? "Device connected" : "Waiting for device";
  $("led").className = device ? "dot ok" : "dot";
}
function settings() {
  modal(
    "Settings",
    "<div class=row><span class=grow>Appearance</span><button onclick=\"theme('dark')\">Dark</button><button onclick=\"theme('light')\">Light</button></div><div class=row><span class=grow>Import folder</span><button onclick=\"$('sheet').close();folder()\">Choose folder</button></div><p>iFlow checks files against the device and resumes unfinished jobs when reopened. Existing files are never overwritten.</p>",
  );
}
function help() {
  modal(
    "Help & support",
    '<p>Choose a source, scan it, select files, then choose a local destination. iFlow verifies each file before marking the transfer complete.</p><p>If the phone disconnects, leave iFlow running. For repeated Trust alerts, unlock the device and check pairing in Apple Devices.</p><details ontoggle="if(this.open)logs()"><summary>Diagnostics</summary><pre id=logs>Reading activity…</pre><p>Review the report for personal information before sharing.</p><div class=row><button onclick="logs()">Refresh</button><button id=export disabled class=primary onclick="native(\'export:\'+logText)">Export to .md</button></div></details>',
  );
}
async function logs() {
  const r = await api("logs");
  let lines = r.lines
    .map((x) => x.replace(/^(\d+) /, (_, n) => new Date(+n * 1000).toISOString() + "  "))
    .join("\n");
  if ($("logs")) $("logs").textContent = lines || "No events yet.";
  if ($("export")) $("export").disabled = false;
  logText =
    "# iFlow diagnostics\n\nGenerated " +
    new Date().toISOString() +
    "\n\nWindows · iFlow 0.1.0 · " +
    (device ? device.product + " / " + device.version : "Device unavailable") +
    "\n\n## Activity\n\n" +
    lines
      .split("\n")
      .map((l) => "    " + l)
      .join("\n") +
    "\n";
}
async function poll() {
  try {
    const s = await api("status");
    if (!last.phase && s.phase !== "Ready") {
      const j = await api("job");
      if (j.dest) {
        dest = j.dest;
        $("destination").textContent = dest;
        $("destination").title = dest;
        $("src").textContent = sources.find((x) => x[1] === j.app && x[2] === j.root)?.[0] || "Shared files";
        $("root").textContent = j.root;
        if (j.items) {
          files = j.items;
          config = { app: j.app, root: j.root, device: j.device, unique: j.unique };
          $("title").textContent = "Transfer queue";
          render();
        }
        if (j.info) {
          device = j.info;
          $("device").textContent = device.name;
          $("model").textContent = device.product + " \u00b7 " + device.version;
        }
      }
    }
    if (last.phase !== s.phase && ["Finished", "Stopped"].includes(s.phase)) {
      $("connection").textContent = s.phase === "Finished" ? "Import complete" : "Check transfer";
      $("led").className = s.phase === "Finished" ? "dot ok" : "dot";
      say(
        s.phase === "Finished"
          ? "Review the verification report before removing originals."
          : "Partial files kept. Review the issue above.",
      );
    }
    last = s;
    busy = !["Ready", "Finished", "Stopped"].includes(s.phase);
    native(busy ? "busy" : "idle");
    if (busy && s.name) {
      $("connection").textContent = s.phase === "Reconnecting" ? "Waiting for device" : "Transfer active";
      $("led").className = s.phase === "Reconnecting" ? "dot" : "dot ok";
    }
    if (files && (s.name || "") !== lastRenderedName) {
      lastRenderedName = s.name || "";
      render();
    }
    $("job").hidden = s.phase === "Ready";
    $("phase").textContent =
      (s.phase === "Finished" && s.empty ? "Completed with empty files" : s.phase) +
      (s.total ? " · " + s.done + " of " + s.total + " verified" : "");
    $("speed").textContent = s.speed ? s.speed.toFixed(1) + " MB/s USB" : "";
    $("detail").textContent =
      s.phase === "Reconnecting"
        ? "Waiting for the trusted device. Your progress is saved."
        : s.message ||
          [s.name, s.size ? size(s.bytes || 0) + " of " + size(s.size) : ""]
            .filter(Boolean)
            .join(" \u00b7 ") ||
          "";
    $("stop").hidden = $("pause").hidden = !busy;
    if (!busy) {
      paused = false;
      $("pause").textContent = "Pause";
    }
    $("retry").hidden = s.phase !== "Stopped";
    $("clear").hidden = busy;
    $("progress").value = s.phase === "Finished" ? 1 : s.size ? (s.bytes || 0) / s.size : 0;
    update();
  } catch (e) {
    say("Transfer engine unavailable. Reopen iFlow to resume.");
  } finally {
    setTimeout(poll, 850);
  }
}
document.onkeydown = (e) => {
  if (e.ctrlKey && e.key === "k") {
    e.preventDefault();
    $("search").focus();
  }
};
render();
poll();
setTimeout(async () => {
  if (!scanning && !busy && (await api("connected")).connected) refresh();
}, 1400);
