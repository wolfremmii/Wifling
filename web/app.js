"use strict";

const REFRESH_MS = 4000;

const $ = (id) => document.getElementById(id);

const sender = $("sender");
const picker = $("picker");

let computer = text("computer");
let receives = true;

/** Messages for the answers of the server. */
const REFUSALS = { 403: "sendOnly", 404: "oldLink", 408: "interrupted", 507: "diskFull" };

function createText(className, content) {
  const span = document.createElement("span");
  span.className = className;
  span.textContent = content;
  return span;
}

function createIcon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", `#icon-${name}`);
  svg.append(use);
  return svg;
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
    const row = document.createElement("li");
    row.className = "row";
    const note = createText("detail", text("waiting"));
    row.append(createText("name", file.name), note);
    $("outgoing").append(row);
    batch.push({ file, row, note, loaded: 0, state: "waiting" });
  }
  sendNext();
}

/** Sends one file at a time: a phone's Wi-Fi gains nothing from parallel uploads. */
function sendNext() {
  if (sending) return;
  const item = batch.find((candidate) => candidate.state === "waiting");
  if (!item) {
    draw();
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
      item.note.textContent = text("sent");
    }
    sendNext();
  };

  // fetch() cannot report upload progress, XMLHttpRequest can.
  const request = new XMLHttpRequest();
  request.open("PUT", `api/upload?name=${encodeURIComponent(item.file.name)}`);
  request.upload.onprogress = (event) => {
    item.loaded = Math.min(event.loaded, item.file.size);
    draw();
  };
  request.onload = () => {
    if (request.status === 200) finish(null);
    else finish(text(REFUSALS[request.status] ?? "refused"));
  };
  request.onerror = () => finish(text("interrupted"));
  request.onabort = () => finish(text("stopped"));
  request.send(item.file);
  draw();
}

function addRetry(item) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "retry";
  button.textContent = text("tryAgain");
  button.setAttribute("aria-label", text("tryAgainFile", { name: item.file.name }));
  button.onclick = () => {
    button.remove();
    item.row.classList.remove("is-failed");
    item.note.textContent = text("waiting");
    item.state = "waiting";
    sendNext();
  };
  item.row.append(button);
}

/** Shows the current file on the card, or the result when nothing is being sent. */
function draw() {
  const current = batch.find((item) => item.state === "sending");
  const sent = batch.filter((item) => item.state === "sent");
  const failed = batch.length - sent.length;
  // A single file stays on the card when it is sent; several are summed up.
  const featured = current ?? (batch.length === 1 && sent.length === 1 ? sent[0] : null);

  $("card").hidden = batch.length === 0;
  for (const item of batch) item.row.hidden = item === featured;

  if (current) {
    const position = batch.indexOf(current) + 1;
    showNow({
      title: current.file.name,
      detail:
        batch.length > 1
          ? text("position", { number: position, total: batch.length })
          : text("sendingTo", { computer }),
      done: current.file.size ? current.loaded / current.file.size : 0,
      loaded: humanSize(current.loaded),
      total: humanSize(current.file.size),
    });
  } else if (batch.length > 0) {
    const size = humanSize(sent.reduce((sum, item) => sum + item.file.size, 0));
    const result = sent.length
      ? text("filesSent", { count: sent.length })
      : text("filesNotSent", { count: failed });
    let detail = "";
    if (sent.length) detail = failed ? text("alsoNotSent", { count: failed }) : text("savedOn", { computer });
    showNow({
      title: featured ? featured.file.name : result,
      detail,
      done: sent.length / batch.length,
      loaded: "",
      total: sent.length ? size : "",
    });
    $("status").textContent = `${result}. ${detail}`;
  }

  $("cover-icon").setAttribute("href", !current && failed === 0 ? "#icon-done" : "#icon-file");
  showPreview(featured?.file ?? null);
}

function showNow({ title, detail, done, loaded, total }) {
  $("now-title").textContent = title;
  $("now-detail").textContent = detail;
  $("bar").style.transform = `scaleX(${done})`;
  $("loaded").textContent = loaded;
  $("total").textContent = total;
}

let previewed = null;

/** Puts a photo in place of the file icon. Formats the browser cannot show keep the icon. */
function showPreview(file) {
  if (file === previewed) return;
  previewed = file;
  const image = $("preview");
  if (image.src) URL.revokeObjectURL(image.src);
  image.hidden = true;
  image.removeAttribute("src");
  if (file?.type.startsWith("image/")) image.src = URL.createObjectURL(file);
}

$("preview").addEventListener("load", (event) => {
  event.target.hidden = false;
});

picker.addEventListener("change", () => {
  enqueue([...picker.files]);
  picker.value = "";
});

// A computer's browser can open the page too, and there files are easier to drop.
document.addEventListener("dragover", (event) => {
  event.preventDefault();
  sender.classList.toggle("is-target", receives);
});
document.addEventListener("dragleave", (event) => {
  if (!event.relatedTarget) sender.classList.remove("is-target");
});
document.addEventListener("drop", (event) => {
  event.preventDefault();
  sender.classList.remove("is-target");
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
      const item = document.createElement("li");
      const link = document.createElement("a");
      link.className = "row";
      link.href = `files/${file.id}`;
      link.download = file.name;
      link.setAttribute("aria-label", text("save", { name: file.name, size: humanSize(file.size) }));
      link.append(
        createText("name", file.name),
        createText("detail", humanSize(file.size)),
        createIcon("save"),
      );
      item.append(link);
      return item;
    }),
  );
  $("incoming").hidden = files.length === 0;
  $("empty").hidden = files.length > 0;
}

async function refresh() {
  try {
    const response = await fetch("api/files");
    if (!response.ok) throw new Error(String(response.status));
    const listing = await response.json();
    computer = listing.computer || text("computer");
    receives = listing.receives;
    $("computer").textContent = computer;
    sender.hidden = !receives;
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

keepRefreshing();
