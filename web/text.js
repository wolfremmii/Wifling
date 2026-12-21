"use strict";

/** Texts of both pages. The language follows the settings of the phone or the computer. */
const TEXTS = {
  en: {
    computer: "the computer",
    codeAlt: "QR code with the address of the phone page",
    scanPage: "Wifling: scan to connect",
    scanTitle: "Scan with your phone's camera",
    scanHint: "The phone must be on the same Wi-Fi. Keep the Wifling window open while you send files.",
    orOpen: "Or open this address:",
    offline: "Can't reach the computer. Check that Wifling is still running and that this phone is on the same Wi-Fi.",
    sendSection: "Send to the computer",
    sendFiles: "Send files",
    onComputer: "On the computer",
    noFiles: "No files here yet. Drop them onto the Wifling program on the computer, then scan the new code.",
    save: "Save {name}, {size}",
    waiting: "Waiting",
    sent: "Sent",
    position: "{number} of {total}",
    sendingTo: "Sending to {computer}",
    savedOn: "Saved on {computer}",
    filesSent: { one: "{count} file sent", other: "{count} files sent" },
    filesNotSent: { one: "{count} file not sent", other: "{count} files not sent" },
    alsoNotSent: "{count} not sent",
    tryAgain: "Try again",
    tryAgainFile: "Try again: {name}",
    oldLink: "This link is out of date. Scan the new code.",
    sendOnly: "This computer only sends files.",
    interrupted: "Not sent, the connection was lost.",
    stopped: "Not sent, the transfer was stopped.",
    diskFull: "The computer's disk is full.",
    refused: "The computer could not save the file.",
    units: ["B", "KB", "MB", "GB", "TB"],
  },
  ru: {
    computer: "ПК",
    codeAlt: "QR-код с адресом страницы для телефона",
    scanPage: "Wifling: отсканируйте код",
    scanTitle: "Наведите на код камеру телефона",
    scanHint: "Телефон должен быть в той же сети Wi-Fi. Не закрывайте окно Wifling, пока передаёте файлы.",
    orOpen: "Или откройте этот адрес:",
    offline: "Нет связи с компьютером. Проверьте, что Wifling запущен, а телефон подключён к той же сети Wi-Fi.",
    sendSection: "Отправка на компьютер",
    sendFiles: "Отправить файлы",
    onComputer: "На компьютере",
    noFiles: "Здесь пока нет файлов. Перетащите их на программу Wifling на компьютере и отсканируйте новый код.",
    save: "Сохранить {name}, {size}",
    waiting: "В очереди",
    sent: "Отправлен",
    position: "{number} из {total}",
    sendingTo: "Отправляется на {computer}",
    savedOn: "Сохранено на {computer}",
    filesSent: {
      one: "Отправлен {count} файл",
      few: "Отправлено {count} файла",
      other: "Отправлено {count} файлов",
    },
    filesNotSent: {
      one: "Не отправлен {count} файл",
      few: "Не отправлено {count} файла",
      other: "Не отправлено {count} файлов",
    },
    alsoNotSent: "Не отправлено: {count}",
    tryAgain: "Повторить",
    tryAgainFile: "Повторить: {name}",
    oldLink: "Ссылка устарела. Отсканируйте новый код.",
    sendOnly: "Этот компьютер только отдаёт файлы.",
    interrupted: "Не отправлен, связь прервалась.",
    stopped: "Не отправлен, передача остановлена.",
    diskFull: "На диске компьютера нет места.",
    refused: "Компьютер не смог сохранить файл.",
    units: ["Б", "КБ", "МБ", "ГБ", "ТБ"],
  },
};

// The program fills in data-language when the language is already decided.
const LANGUAGE =
  [document.documentElement.dataset.language, ...navigator.languages]
    .map((tag) => tag.split("-")[0].toLowerCase())
    .find((tag) => tag === "en" || tag === "ru") ?? "en";

const plural = new Intl.PluralRules(LANGUAGE);
const decimal = new Intl.NumberFormat(LANGUAGE, { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/** Returns a text with {placeholders} filled in. `count` also chooses the plural form. */
function text(key, values = {}) {
  let template = TEXTS[LANGUAGE][key];
  if (typeof template === "object") template = template[plural.select(values.count)] ?? template.other;
  return template.replace(/\{(\w+)\}/g, (_, name) => values[name]);
}

function humanSize(bytes) {
  const { units } = TEXTS[LANGUAGE];
  if (bytes < 1000) return `${bytes} ${units[0]}`;
  let value = bytes / 1000;
  let unit = 1;
  while (value >= 999.95 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${decimal.format(value)} ${units[unit]}`;
}

document.documentElement.lang = LANGUAGE;
for (const element of document.querySelectorAll("[data-alt]")) {
  element.alt = text(element.dataset.alt);
}
for (const element of document.querySelectorAll("[data-text]")) {
  element.textContent = text(element.dataset.text);
}
for (const element of document.querySelectorAll("[data-label]")) {
  element.setAttribute("aria-label", text(element.dataset.label));
}
