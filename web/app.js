"use strict";

const REFRESH_MS = 4000;

const $ = (id) => document.getElementById(id);

const throwArea = $("throw");
const picker = $("picker");
const statusLine = $("status");
const flown = $("flown");
const sheet = $("sheet");

let computer = "your computer";
let receives = true;

function humanSize(bytes) {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1000;
  let unit = 0;
  while (value >= 999.95 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

const countFiles = (count) => (count === 1 ? "1 file" : `${count} files`);

/** A list row. File names go in as text, so they cannot inject markup. */
function createRow(name, detail) {
  const row = document.createElement("li");
  row.className = "row";
  const title = document.createElement("span");
  title.className = "name";
  title.textContent = name;
  title.title = name;
  const note = document.createElement("span");
  note.className = "detail";
  note.textContent = detail;
  row.append(title, note);
  return { row, note };
}

/* Sending */

/** Files chosen since the last time everything was sent. */
let batch = [];
let sending = false;

function enqueue(files) {
  if (!receives || files.length === 0) return;
  if (!sending && batch.every((item) => item.state === "sent")) {
    batch = [];
    $("outgoing").replaceChildren();
  }
  for (const file of files) {
    const { row, note } = createRow(file.name, "Waiting");
    $("outgoing").append(row);
    batch.push({ file, row, note, loaded: 0, state: "waiting", retry: null });
  }
  sendNext();
}

/** Sends one file at a time: a phone's Wi-Fi gains nothing from parallel uploads. */
function sendNext() {
  if (sending) return;
  const item = batch.find((candidate) => candidate.state === "waiting");
  if (!item) {
    drawProgress();
    return;
  }
  sending = true;
  item.state = "sending";
  item.loaded = 0;

  const finish = (error) => {
    sending = false;
    if (error) {
      item.state = "failed";
      item.loaded = 0;
      item.note.textContent = error;
      item.row.classList.add("is-failed");
      addRetry(item);
    } else {
      item.state = "sent";
      item.loaded = item.file.size;
      item.note.textContent = `Sent, ${humanSize(item.file.size)}`;
    }
    sendNext();
  };

  // fetch() cannot report upload progress, XMLHttpRequest can.
  const request = new XMLHttpRequest();
  request.open("PUT", `api/upload?name=${encodeURIComponent(item.file.name)}`);
  request.upload.onprogress = (event) => {
    item.loaded = Math.min(event.loaded, item.file.size);
    drawProgress();
  };
  request.onload = () => {
    if (request.status === 200) finish(null);
    else if (request.status === 404) finish("This link is out of date. Scan the new code.");
    else finish(request.responseText || "The computer refused the file.");
  };
  request.onerror = () => finish("Not sent. The connection was lost.");
  request.onabort = () => finish("Not sent. The transfer was stopped.");
  request.send(item.file);
  drawProgress();
}

function addRetry(item) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "action";
  button.textContent = "Try again";
  button.setAttribute("aria-label", `Try again: ${item.file.name}`);
  button.onclick = () => {
    button.remove();
    item.row.classList.remove("is-failed");
    item.note.textContent = "Waiting";
    item.state = "waiting";
    sendNext();
  };
  item.row.append(button);
}

function drawProgress() {
  const sent = batch.filter((item) => item.state === "sent").length;
  const failed = batch.filter((item) => item.state === "failed").length;
  const active = batch.filter((item) => item.state !== "failed");
  const total = active.reduce((sum, item) => sum + item.file.size, 0);
  const loaded = active.reduce((sum, item) => sum + item.loaded, 0);
  const current = batch.find((item) => item.state === "sending");

  if (current) {
    const percent = current.file.size ? Math.floor((current.loaded / current.file.size) * 100) : 0;
    current.note.textContent = `${percent}% of ${humanSize(current.file.size)}`;
    setStatus(`Sending ${sent + 1} of ${active.length}, ${humanSize(loaded)} of ${humanSize(total)}`);
  } else if (failed) {
    setStatus(sent ? `${countFiles(sent)} sent, ${failed} not sent` : `${countFiles(failed)} not sent`);
  } else if (sent) {
    setStatus(`${countFiles(sent)} saved on ${computer}`);
  }

  const done = total ? loaded / total : sent ? 1 : 0;
  throwArea.classList.toggle("is-flying", done > 0);
  moveSheet(done);
}

function setStatus(text) {
  if (statusLine.textContent !== text) statusLine.textContent = text;
}

/** The sheet flies from the phone to the computer as the bytes do. */
function moveSheet(done) {
  flown.style.strokeDashoffset = String(1 - done);
  const point = flown.getPointAtLength(flown.getTotalLength() * done);
  const tilt = -24 + done * 48;
  sheet.setAttribute("transform", `translate(${point.x} ${point.y}) rotate(${tilt})`);
}

picker.addEventListener("change", () => {
  enqueue([...picker.files]);
  picker.value = "";
});

// A computer's browser can open the page too, and there files are easier to drop.
document.addEventListener("dragover", (event) => {
  event.preventDefault();
  throwArea.classList.toggle("is-target", receives);
});
document.addEventListener("dragleave", (event) => {
  if (!event.relatedTarget) throwArea.classList.remove("is-target");
});
document.addEventListener("drop", (event) => {
  event.preventDefault();
  throwArea.classList.remove("is-target");
  enqueue([...event.dataTransfer.files]);
});

window.addEventListener("beforeunload", (event) => {
  if (sending) event.preventDefault();
});

/* Receiving */

let shownFiles = "";

function showFiles(files) {
  // Rebuilding an unchanged list would drop the focus and interrupt a tap.
  const key = JSON.stringify(files);
  if (key === shownFiles) return;
  shownFiles = key;

  $("incoming").replaceChildren(
    ...files.map((file) => {
      const { row } = createRow(file.name, humanSize(file.size));
      const link = document.createElement("a");
      link.className = "action";
      link.href = `files/${file.id}`;
      link.download = file.name;
      link.textContent = "Save";
      link.setAttribute("aria-label", `Save ${file.name}`);
      row.append(link);
      return row;
    }),
  );
  $("empty").hidden = files.length > 0;
}

async function refresh() {
  try {
    const response = await fetch("api/files");
    if (!response.ok) throw new Error(String(response.status));
    const listing = await response.json();
    computer = listing.computer;
    receives = listing.receives;
    $("computer").textContent = computer;
    throwArea.hidden = !receives;
    showFiles(listing.files);
    $("offline").hidden = true;
  } catch {
    $("offline").hidden = false;
  }
}

async function keepRefreshing() {
  if (!document.hidden) await refresh();
  setTimeout(keepRefreshing, REFRESH_MS);
}

document.addEventListener("visibilitychange", () => {
  if (!document.hidden) refresh();
});

moveSheet(0);
keepRefreshing();
