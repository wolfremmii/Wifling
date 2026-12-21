//! Messages of the program window in English and Russian. The pages have their own texts in
//! `web/text.js`, because the phone and the computer may use different languages.

use std::fmt::{Display, Write};

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Language {
    En,
    Ru,
}

pub struct Text {
    /// The language code the pages understand.
    pub code: &'static str,
    pub scan_in_browser: &'static str,
    pub if_not_opened: &'static str,
    pub scan_here: &'static str,
    pub same_wifi: &'static str,
    pub sharing: &'static str,
    pub saving_to: &'static str,
    pub other_addresses: &'static str,
    pub to_stop: &'static str,
    pub how_to_stop: &'static str,
    pub stopped: &'static str,
    pub to_phone: &'static str,
    pub from_phone: &'static str,
    pub press_enter: &'static str,
    pub no_such_file: &'static str,
    pub network_unreadable: &'static str,
    pub no_network: &'static str,
    pub no_downloads: &'static str,
    pub not_a_folder: &'static str,
    pub address_unusable: &'static str,
    pub server_stopped: &'static str,
    pub items: fn(usize) -> String,
    pub units: [&'static str; 5],
    pub decimal_point: &'static str,
}

pub static ENGLISH: Text = Text {
    code: "en",
    scan_in_browser: "Scan the QR code in your browser with your phone's camera.",
    if_not_opened: "If it did not open, go to {}",
    scan_here: "Scan the code with your phone's camera, or open {}",
    same_wifi: "The phone must be on the same Wi-Fi.",
    sharing: "Sharing",
    saving_to: "Saving to",
    other_addresses: "Page does not open? Try --ip with one of: {}",
    to_stop: "To stop",
    how_to_stop: "press Ctrl+C or close this window",
    stopped: "Stopped. The address no longer works.",
    to_phone: "To phone",
    from_phone: "From phone",
    press_enter: "Press Enter to close this window.",
    no_such_file: "There is no file or folder named {}.",
    network_unreadable: "Could not read the network settings: {}",
    no_network: "This computer is not connected to a network. Connect it to the same Wi-Fi as the phone.",
    no_downloads: "Could not find your Downloads folder. Choose one with --inbox.",
    not_a_folder: "{} is not a folder.",
    address_unusable: "Could not use the address {}: {}",
    server_stopped: "The server stopped: {}",
    items: |count| format!("{count} {}", if count == 1 { "item" } else { "items" }),
    units: ["B", "KB", "MB", "GB", "TB"],
    decimal_point: ".",
};

pub static RUSSIAN: Text = Text {
    code: "ru",
    scan_in_browser: "Наведите камеру телефона на QR-код в браузере.",
    if_not_opened: "Если страница не открылась, перейдите по адресу {}",
    scan_here: "Наведите камеру телефона на код или откройте {}",
    same_wifi: "Телефон должен быть в той же сети Wi-Fi.",
    sharing: "Доступно",
    saving_to: "Сохранять в",
    other_addresses: "Страница не открывается? Попробуйте --ip с одним из адресов: {}",
    to_stop: "Остановить",
    how_to_stop: "нажмите Ctrl+C или закройте это окно",
    stopped: "Остановлено. Адрес больше не работает.",
    to_phone: "На телефон",
    from_phone: "С телефона",
    press_enter: "Нажмите Enter, чтобы закрыть окно.",
    no_such_file: "Нет файла или папки {}.",
    network_unreadable: "Не удалось прочитать настройки сети: {}",
    no_network: "Компьютер не подключён к сети. Подключите его к тому же Wi-Fi, что и телефон.",
    no_downloads: "Не удалось найти папку «Загрузки». Укажите другую через --inbox.",
    not_a_folder: "{}: это не папка.",
    address_unusable: "Не удалось использовать адрес {}: {}",
    server_stopped: "Сервер остановился: {}",
    items: |count| {
        let word = match (count % 10, count % 100) {
            (1, last) if last != 11 => "объект",
            (2..=4, last) if !(12..=14).contains(&last) => "объекта",
            _ => "объектов",
        };
        format!("{count} {word}")
    },
    units: ["Б", "КБ", "МБ", "ГБ", "ТБ"],
    decimal_point: ",",
};

/// Texts in the chosen language, or in the language of the system.
pub fn text(chosen: Option<Language>) -> &'static Text {
    match chosen {
        Some(Language::En) => &ENGLISH,
        Some(Language::Ru) => &RUSSIAN,
        None => choose(system_locale().as_deref()),
    }
}

/// The regional format, such as "ru-RU". Many people keep Windows itself in English, so its
/// display language says less about them.
#[cfg(windows)]
fn system_locale() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, capacity: i32) -> i32;
    }
    let mut name = [0; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: the pointer and the capacity describe the same array.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // The length includes the final zero, and 0 means an error.
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    String::from_utf16(name.get(0..length)?).ok()
}

#[cfg(not(windows))]
fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
}

fn choose(locale: Option<&str>) -> &'static Text {
    let language = locale.and_then(|tag| tag.split(['-', '_']).next());
    match language {
        Some(language) if language.eq_ignore_ascii_case("ru") => &RUSSIAN,
        _ => &ENGLISH,
    }
}

/// Puts the values in place of `{}`, in order. Values are never searched for `{}` themselves.
pub fn fill(template: &str, values: &[&dyn Display]) -> String {
    let mut parts = template.split("{}");
    let mut result = parts.next().unwrap_or_default().to_owned();
    for (index, part) in parts.enumerate() {
        if let Some(value) = values.get(index) {
            let _ = write!(result, "{value}");
        }
        result.push_str(part);
    }
    result
}

/// Prints a line of the program window: a label and its value, aligned with the other lines.
pub fn row(label: &str, value: &dyn Display) {
    println!("  {label:<12}{value}");
}

impl Text {
    /// Formats a size in decimal units, as phones and browsers do: 1 MB is 1,000,000 bytes.
    pub fn size(&self, bytes: u64) -> String {
        if bytes < 1000 {
            return format!("{bytes} {}", self.units[0]);
        }
        let mut value = bytes as f64 / 1000.0;
        let mut unit = 1;
        // 999.95 would be printed as "1000.0".
        while value >= 999.95 && unit + 1 < self.units.len() {
            value /= 1000.0;
            unit += 1;
        }
        let number = format!("{value:.1}").replace('.', self.decimal_point);
        format!("{number} {}", self.units[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_system_language() {
        for tag in ["ru-RU", "ru", "RU_ru", "ru_RU.UTF-8"] {
            assert!(std::ptr::eq(choose(Some(tag)), &RUSSIAN), "{tag}");
        }
        for tag in [Some("en-US"), Some("de-DE"), Some("run"), Some(""), None] {
            assert!(std::ptr::eq(choose(tag), &ENGLISH), "{tag:?}");
        }
    }

    #[test]
    fn fills_values_in_order() {
        assert_eq!(fill("{}: {}", &[&"{}", &2]), "{}: 2");
        assert_eq!(fill("nothing", &[]), "nothing");
    }

    #[test]
    fn picks_a_readable_unit() {
        assert_eq!(ENGLISH.size(0), "0 B");
        assert_eq!(ENGLISH.size(999), "999 B");
        assert_eq!(ENGLISH.size(1000), "1.0 KB");
        assert_eq!(ENGLISH.size(999_999), "1.0 MB");
        assert_eq!(ENGLISH.size(4_700_000_000), "4.7 GB");
        assert_eq!(RUSSIAN.size(3_200_000), "3,2 МБ");
    }

    #[test]
    fn declines_russian_words() {
        for (count, expected) in [
            (1, "1 объект"),
            (3, "3 объекта"),
            (5, "5 объектов"),
            (11, "11 объектов"),
            (12, "12 объектов"),
            (21, "21 объект"),
            (22, "22 объекта"),
        ] {
            assert_eq!((RUSSIAN.items)(count), expected);
        }
        assert_eq!((ENGLISH.items)(1), "1 item");
        assert_eq!((ENGLISH.items)(2), "2 items");
    }
}
