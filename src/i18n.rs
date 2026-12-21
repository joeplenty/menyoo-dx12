//! Zero-dependency external language pack loader (`<menyooStuff>/languages/*.json`).
//!
//! Built-in English (`"en"`) short-circuits on a single relaxed `AtomicBool` load
//! (`0.00 ms` overhead, zero locks, zero heap allocations). Any installed JSON language
//! pack under `<menyooStuff>/languages/*.json` can be switched live without restarting.
//!
//! Expected JSON format:
//! ```json
//! {
//!   "code": "pt-BR",
//!   "name": "Português (BR)",
//!   "strings": {
//!     "Main Menu": "Menu Principal",
//!     "Player Options": "Opções do Jogador"
//!   }
//! }
//! ```

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{OnceLock, RwLock};

/// Lock-free fast-path gate: when `true` (default `"en"`), `tr()` returns `Cow::Borrowed(key)`
/// without acquiring any lock or performing any hash lookup (`0.00 ms`).
static IS_ENGLISH: AtomicBool = AtomicBool::new(true);

/// Lock-free Turkish casing flag (`'i' -> 'İ'`, `'ı' -> 'I'`) for ALL-CAPS headers & banners
/// when a `tr` / `tr-TR` pack is active (`0.00 ms` relaxed atomic check).
static IS_TURKISH: AtomicBool = AtomicBool::new(false);

/// Lock-free flag: the active pack is a right-to-left language (Persian, Arabic, Hebrew, Urdu...),
/// so the menu draws its text right-to-left and right-aligned.
static IS_RTL: AtomicBool = AtomicBool::new(false);

/// Whether `code` (`fa-IR`, `ar`, `he_IL`...) names a language written right to left.
fn is_rtl_code(code: &str) -> bool {
    let primary = code.trim().split(['-', '_']).next().unwrap_or("");
    ["ar", "fa", "he", "ur", "ps", "sd", "ug", "yi", "dv", "ckb"]
        .iter()
        .any(|rtl| primary.eq_ignore_ascii_case(rtl))
}

/// Returns `true` while a right-to-left language pack is active.
#[inline]
pub fn is_rtl() -> bool {
    IS_RTL.load(Ordering::Relaxed)
}

/// Whether `text` is a right-to-left paragraph by the Unicode Bidirectional Algorithm (rules
/// P2/P3): its first strong character, outside isolates (`LRI`/`RLI`/`FSI` ... `PDI`), is right to
/// left (Hebrew, Arabic, Persian... or `RLM` / `ALM`); a first strong left-to-right one (a Latin
/// letter or `LRM`) makes it left to right. Embedding and override marks are not strong.
pub fn starts_rtl(text: &str) -> bool {
    let mut isolates = 0usize;
    for c in text.chars() {
        match c {
            '\u{2066}' | '\u{2067}' | '\u{2068}' => isolates += 1,
            '\u{2069}' => isolates = isolates.saturating_sub(1),
            _ if isolates > 0 => {}
            c if is_strong_rtl(c) => return true,
            '\u{200E}' => return false,
            c if c.is_alphabetic() => return false,
            _ => {}
        }
    }
    false
}

/// Whether `text` is a left-to-right paragraph by its own first strong character (UAX #9 P2/P3):
/// a Latin (or other left-to-right) letter or `LRM` comes before any right-to-left one. A text with
/// no strong character (only numbers or signs) is neither, and follows the menu's direction.
pub fn starts_ltr(text: &str) -> bool {
    let mut isolates = 0usize;
    for c in text.chars() {
        match c {
            '\u{2066}' | '\u{2067}' | '\u{2068}' => isolates += 1,
            '\u{2069}' => isolates = isolates.saturating_sub(1),
            _ if isolates > 0 => {}
            c if is_strong_rtl(c) => return false,
            '\u{200E}' => return true,
            c if c.is_alphabetic() => return true,
            _ => {}
        }
    }
    false
}

/// `kept`, the start of a text that is too long, with `...` after it. The dots never follow a space
/// or an opening bracket (`Service Worker (...` reads as a broken pair). In a text with right-to-left
/// letters whose cut falls in an English piece (its last letter is Latin), an `LRM` goes before the
/// dots, so they stay right after the cut word instead of moving to the far end of the line.
pub fn with_ellipsis(kept: &str) -> String {
    let trimmed = kept.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '(' | '[' | '{' | '<' | '\u{200E}' | '\u{200F}')
    });
    let mut out = String::with_capacity(trimmed.len() + 6);
    out.push_str(trimmed);
    let last_letter_ltr = trimmed
        .chars()
        .rev()
        .find(|&c| is_strong_rtl(c) || c.is_alphabetic())
        .is_some_and(|c| !is_strong_rtl(c));
    if last_letter_ltr && trimmed.chars().any(is_strong_rtl) {
        out.push('\u{200E}');
    }
    out.push_str("...");
    out
}

/// Whether `c` is a right-to-left letter (bidirectional class R or AL) or `RLM`.
pub fn is_strong_rtl_char(c: char) -> bool {
    is_strong_rtl(c)
}

/// Characters of Unicode bidirectional class R or AL (Unicode 15.1): Hebrew, Arabic, Persian,
/// Syriac, Thaana, N'Ko... letters, `RLM` and `ALM`; and the right-to-left scripts outside the
/// Basic Multilingual Plane. Digits, signs and combining marks of these scripts are not strong.
fn is_strong_rtl(c: char) -> bool {
    matches!(
        c,
        '\u{05BE}' | '\u{05C0}' | '\u{05C3}' | '\u{05C6}' | '\u{05D0}'..='\u{05EA}' |
        '\u{05EF}'..='\u{05F4}' | '\u{0608}' | '\u{060B}' | '\u{060D}' |
        '\u{061B}'..='\u{064A}' | '\u{066D}'..='\u{066F}' | '\u{0671}'..='\u{06D5}' |
        '\u{06E5}'..='\u{06E6}' | '\u{06EE}'..='\u{06EF}' | '\u{06FA}'..='\u{070D}' |
        '\u{070F}'..='\u{0710}' | '\u{0712}'..='\u{072F}' | '\u{074D}'..='\u{07A5}' |
        '\u{07B1}' | '\u{07C0}'..='\u{07EA}' | '\u{07F4}'..='\u{07F5}' | '\u{07FA}' |
        '\u{07FE}'..='\u{0815}' | '\u{081A}' | '\u{0824}' | '\u{0828}' |
        '\u{0830}'..='\u{083E}' | '\u{0840}'..='\u{0858}' | '\u{085E}' |
        '\u{0860}'..='\u{086A}' | '\u{0870}'..='\u{088E}' | '\u{08A0}'..='\u{08C9}' |
        '\u{200F}' | '\u{FB1D}' | '\u{FB1F}'..='\u{FB28}' | '\u{FB2A}'..='\u{FB36}' |
        '\u{FB38}'..='\u{FB3C}' | '\u{FB3E}' | '\u{FB40}'..='\u{FB41}' |
        '\u{FB43}'..='\u{FB44}' | '\u{FB46}'..='\u{FBC2}' | '\u{FBD3}'..='\u{FD3D}' |
        '\u{FD50}'..='\u{FD8F}' | '\u{FD92}'..='\u{FDC7}' | '\u{FDF0}'..='\u{FDFC}' |
        '\u{FE70}'..='\u{FE74}' | '\u{FE76}'..='\u{FEFC}'
        | '\u{10800}'..='\u{10FFF}'
        | '\u{1E800}'..='\u{1EFFF}'
    )
}

#[inline]
fn is_turkish_code(code: &str) -> bool {
    let trimmed = code.trim();
    trimmed.eq_ignore_ascii_case("tr")
        || trimmed.len() >= 3
            && trimmed[..2].eq_ignore_ascii_case("tr")
            && (trimmed.as_bytes()[2] == b'-' || trimmed.as_bytes()[2] == b'_')
}

#[inline]
fn is_english_us_code(code: &str) -> bool {
    let trimmed = code.trim();
    trimmed.eq_ignore_ascii_case("en-us") || trimmed.eq_ignore_ascii_case("en_us")
}

#[derive(Clone, Debug)]
struct LanguagePack {
    code: String,
    name: String,
    strings: HashMap<String, String>,
    strings_ci: HashMap<String, String>,
    /// Entries whose key is a text the menu builds at run time (see [`TextTemplate`]).
    templates: Vec<TextTemplate>,
}

/// A language entry whose English key is a text the menu builds at run time, with its changing
/// parts written as in the code: `"Warped -> {}"`, `"Saved \"{label}\" ({cnt} weapons)"`. A shown
/// text that fits the key gets the translation, with each changing part put in its slot (and
/// translated too when it is a key itself, such as a weather name).
#[derive(Clone, Debug)]
struct TextTemplate {
    /// Fixed text around and between the slots: one more entry than `slots`.
    parts: Vec<String>,
    /// Slot names, `""` for an unnamed slot (`{}`, `{:.1}`).
    slots: Vec<String>,
    translation: String,
}

/// Splits a template key into its fixed parts and slot names. Returns `None` for a key that is not
/// a usable template: no slot, an escaped brace, two slots with nothing between them, or fewer than
/// three letters of fixed text (too general to match safely).
fn parse_template(key: &str) -> Option<(Vec<String>, Vec<String>)> {
    if !key.contains('{') || key.contains("{{") || key.contains("}}") {
        return None;
    }
    let mut parts = Vec::new();
    let mut slots = Vec::new();
    let mut rest = key;
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        let inner = &rest[open + 1..close];
        if inner.contains('{') {
            return None;
        }
        parts.push(rest[..open].to_owned());
        slots.push(inner.split(':').next().unwrap_or("").trim().to_owned());
        rest = &rest[close + 1..];
    }
    if rest.contains('}') {
        return None;
    }
    parts.push(rest.to_owned());
    let letters = parts.iter().flat_map(|p| p.chars()).filter(|c| c.is_alphabetic()).count();
    if letters < 3 || parts[1..parts.len() - 1].iter().any(String::is_empty) {
        return None;
    }
    Some((parts, slots))
}

/// The changing parts of `text` if it fits the template, else `None`.
fn match_template<'a>(t: &TextTemplate, text: &'a str) -> Option<Vec<&'a str>> {
    let first = t.parts.first()?;
    let last = t.parts.last()?;
    if text.len() < first.len() + last.len() || !text.starts_with(first.as_str()) || !text.ends_with(last.as_str()) {
        return None;
    }
    let end = text.len() - last.len();
    let mut pos = first.len();
    let mut values = Vec::with_capacity(t.slots.len());
    for part in &t.parts[1..t.parts.len() - 1] {
        let found = pos + text.get(pos..end)?.find(part.as_str())?;
        if found == pos {
            return None;
        }
        values.push(&text[pos..found]);
        pos = found + part.len();
    }
    if pos >= end {
        return None;
    }
    values.push(&text[pos..end]);
    Some(values)
}

/// Fills the slots of a template translation with the values taken from the shown text: a named
/// slot by its name, an unnamed one by its place among the unnamed slots of the key.
fn fill_template(pack: &LanguagePack, t: &TextTemplate, values: &[&str], depth: u8) -> Option<String> {
    let named = |name: &str| t.slots.iter().position(|s| s == name).map(|i| values[i]);
    let unnamed: Vec<&str> = t.slots.iter().zip(values).filter(|(s, _)| s.is_empty()).map(|(_, v)| *v).collect();
    let mut next_unnamed = 0;
    let mut out = String::with_capacity(t.translation.len() + 16);
    let mut rest = t.translation.as_str();
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        let name = rest[open + 1..close].split(':').next().unwrap_or("").trim();
        let value = if name.is_empty() {
            let v = unnamed.get(next_unnamed).copied()?;
            next_unnamed += 1;
            v
        } else {
            named(name)?
        };
        out.push_str(&rest[..open]);
        match translate_slot(pack, t, value, depth) {
            Some(tr) => out.push_str(&tr),
            None => out.push_str(value),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// The translation of a value taken from a slot of a shown text: its context entry (a weather name
/// in a weather text), its own entry (`ON`, `Player`), its number-free entry or a template entry.
/// Nothing else: a value can be a name (a ped, an animation, a place), and a name must not be
/// translated piece by piece (the `(Light)` of `Zombie Attack (Light)`, the `Break` of a weapon).
fn translate_slot(pack: &LanguagePack, t: &TextTemplate, value: &str, depth: u8) -> Option<String> {
    if !value.chars().any(char::is_alphabetic) {
        return None;
    }
    if let Some(hit) = template_context_hit(pack, t, value) {
        return Some(hit);
    }
    // A key name (`Home`, `HOME`, `Delete`) is the name of a key, not a word: it stays as it is.
    if crate::config::is_key_name(value) {
        return None;
    }
    lookup_in_pack(pack, value)
        .or_else(|| lookup_numbered(pack, value))
        .or_else(|| if depth + 1 < 3 { lookup_template(pack, value, depth + 1) } else { None })
}

/// The slot names of a template key written as in the code (`""` for an unnamed slot such as `{}`
/// or `{:08X}`), in order; `None` when a brace is not closed.
fn slot_names(key: &str) -> Option<Vec<&str>> {
    let mut names = Vec::new();
    let mut rest = key;
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        names.push(rest[open + 1..close].split(':').next().unwrap_or("").trim());
        rest = &rest[close + 1..];
    }
    Some(names)
}

/// Puts `values`, given in the order of the slots of `key`, into the slots of `text` (`key` itself
/// or its translation): a named slot by its name, an unnamed one by its place among the unnamed
/// slots. `None` when the counts do not fit or `text` has a slot that `key` does not.
fn fill_slots(key: &str, text: &str, values: &[&str]) -> Option<String> {
    let names = slot_names(key)?;
    if names.len() != values.len() {
        return None;
    }
    let unnamed: Vec<&str> = names.iter().zip(values).filter(|(n, _)| n.is_empty()).map(|(_, v)| *v).collect();
    let mut next_unnamed = 0;
    let mut out = String::with_capacity(text.len() + values.iter().map(|v| v.len()).sum::<usize>());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let close = open + rest[open..].find('}')?;
        let name = rest[open + 1..close].split(':').next().unwrap_or("").trim();
        let value = if name.is_empty() {
            let v = unnamed.get(next_unnamed).copied()?;
            next_unnamed += 1;
            v
        } else {
            names.iter().position(|n| *n == name).map(|i| values[i])?
        };
        out.push_str(&rest[..open]);
        out.push_str(value);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Builds a text from a template key written as in the code (`"[{}] {} -> {tgt_lbl}"`) and its
/// values, given in the order of the key's slots (format slots such as `{:08X}` take the value
/// already written). The active pack's translation of the key gets each value in its own slot. The
/// values are put in exactly as given, so a name (a ped, an animation) stays whole; pass a
/// translated value ([`tr`], [`tr_name`]) for a slot that holds a menu text. English, or a pack
/// without the key, fills the key itself, which gives the same text as `format!`.
pub fn tr_fmt(key: &str, values: &[&str]) -> String {
    if !IS_ENGLISH.load(Ordering::Relaxed) {
        let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
        if let Some(out) = st
            .active_idx
            .and_then(|i| st.packs.get(i))
            .and_then(|pack| pack.strings.get(key))
            .and_then(|translation| fill_slots(key, translation, values))
        {
            return out;
        }
    }
    fill_slots(key, key, values).unwrap_or_else(|| key.to_owned())
}

/// The English text of a template key and its values, whatever language is active: the same text
/// as `format!` with the values already written (see [`tr_fmt`]).
pub fn fill_key(key: &str, values: &[&str]) -> String {
    fill_slots(key, key, values).unwrap_or_else(|| key.to_owned())
}

/// Translates `name`, an entry of the name list `context` (`"Tattoo Zone"`, `"Item Category"`),
/// only through its own key `"<context>: <name>"`. A name is never looked up as an ordinary menu
/// text, so the body zone `Back` never shows as the go-back command. English, or no such key, shows
/// `name` itself.
pub fn tr_name<'a>(context: &str, name: &'a str) -> Cow<'a, str> {
    if IS_ENGLISH.load(Ordering::Relaxed) || name.is_empty() {
        return Cow::Borrowed(name);
    }
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    match st
        .active_idx
        .and_then(|i| st.packs.get(i))
        .and_then(|pack| pack.strings.get(&format!("{context}: {name}")))
    {
        Some(hit) => Cow::Owned(hit.clone()),
        None => Cow::Borrowed(name),
    }
}

/// Name lists whose entries can be the same English word as a menu command (the weather `Clear`
/// and the button `Clear`) get keys of their own, `"<context>: <name>"`.
const NAME_CONTEXTS: [&str; 1] = ["Weather"];

/// The context entry for `value` when the template's fixed text names the context
/// (`"Set weather: {}"` holds a weather name).
fn template_context_hit(pack: &LanguagePack, t: &TextTemplate, value: &str) -> Option<String> {
    let fixed = t.parts.concat().to_lowercase();
    NAME_CONTEXTS
        .iter()
        .filter(|ctx| fixed.contains(&ctx.to_lowercase()))
        .find_map(|ctx| pack.strings.get(&format!("{ctx}: {value}")).cloned())
}

/// Translates `text`, an entry of the name list `context` (`"Weather"`), through its own key
/// `"<context>: <text>"` first, then like [`tr`]. English, or no such key, shows `text` itself.
pub fn tr_in<'a>(context: &str, text: &'a str) -> Cow<'a, str> {
    if IS_ENGLISH.load(Ordering::Relaxed) || text.is_empty() {
        return Cow::Borrowed(text);
    }
    {
        let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
        if let Some(hit) = st
            .active_idx
            .and_then(|i| st.packs.get(i))
            .and_then(|pack| pack.strings.get(&format!("{context}: {text}")))
        {
            return Cow::Owned(hit.clone());
        }
    }
    tr(text)
}

/// Translates a text built at run time through the pack's template entries.
fn lookup_template(pack: &LanguagePack, text: &str, depth: u8) -> Option<String> {
    pack.templates
        .iter()
        .find_map(|t| match_template(t, text).and_then(|values| fill_template(pack, t, &values, depth)))
}

#[derive(Debug)]
struct I18nState {
    active_code: String,
    active_idx: Option<usize>,
    packs: Vec<LanguagePack>,
}

impl Default for I18nState {
    fn default() -> Self {
        Self {
            active_code: "en".to_owned(),
            active_idx: None,
            packs: Vec::new(),
        }
    }
}

static STATE: OnceLock<RwLock<I18nState>> = OnceLock::new();

fn state_lock() -> &'static RwLock<I18nState> {
    STATE.get_or_init(|| RwLock::new(I18nState::default()))
}

fn find_pack_index(packs: &[LanguagePack], requested: &str) -> Option<usize> {
    if let Some(idx) = packs.iter().position(|p| p.code.eq_ignore_ascii_case(requested)) {
        return Some(idx);
    }
    if !requested.contains('-') && !requested.contains('_') {
        let mut dash_prefix = String::with_capacity(requested.len() + 1);
        dash_prefix.push_str(requested);
        dash_prefix.push('-');
        let mut under_prefix = String::with_capacity(requested.len() + 1);
        under_prefix.push_str(requested);
        under_prefix.push('_');
        if let Some(idx) = packs.iter().position(|p| {
            p.code.len() > dash_prefix.len()
                && (p.code[..dash_prefix.len()].eq_ignore_ascii_case(&dash_prefix)
                    || p.code[..under_prefix.len()].eq_ignore_ascii_case(&under_prefix))
        }) {
            return Some(idx);
        }
    }
    packs.iter().position(|p| p.name.eq_ignore_ascii_case(requested))
}

/// Scans `<stuff_dir>/languages/*.json` and activates `active_code` (falling back to `"en"`).
pub fn init_languages(stuff_dir: &Path, active_code: &str) {
    #[cfg(test)]
    let _parallel_test_guard = acquire_i18n_lock_if_not_held();
    let packs = scan_language_dir(&stuff_dir.join("languages"));
    let requested = active_code.trim();
    {
        let mut st = state_lock().write().unwrap_or_else(|e| e.into_inner());
        st.packs = packs;
        if requested.is_empty()
            || requested.eq_ignore_ascii_case("en")
            || requested.eq_ignore_ascii_case("english")
        {
            st.active_code = "en".to_owned();
            st.active_idx = None;
            IS_ENGLISH.store(true, Ordering::Release);
            IS_TURKISH.store(false, Ordering::Release);
            IS_RTL.store(false, Ordering::Release);
        } else if let Some(idx) = find_pack_index(&st.packs, requested) {
            let code = st.packs[idx].code.clone();
            IS_TURKISH.store(is_turkish_code(&code), Ordering::Release);
            IS_RTL.store(is_rtl_code(&code), Ordering::Release);
            st.active_code = code;
            st.active_idx = Some(idx);
            IS_ENGLISH.store(false, Ordering::Release);
        } else {
            st.active_code = "en".to_owned();
            st.active_idx = None;
            IS_ENGLISH.store(true, Ordering::Release);
            IS_TURKISH.store(false, Ordering::Release);
            IS_RTL.store(false, Ordering::Release);
        }
    }
}

/// Re-scans `<stuff_dir>/languages/*.json` while preserving the active language code if still present.
/// Returns the number of loaded external language packs.
pub fn reload_languages(stuff_dir: &Path) -> usize {
    let prev = active_language();
    init_languages(stuff_dir, &prev);
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    st.packs.len()
}

/// Switches the active UI language (`"en"` = built-in English, `0.00 ms` atomic bypass).
/// Returns `true` if the language was found and activated, `false` otherwise.
pub fn set_language(code: &str) -> bool {
    #[cfg(test)]
    let _parallel_test_guard = acquire_i18n_lock_if_not_held();
    let trimmed = code.trim();
    let mut st = state_lock().write().unwrap_or_else(|e| e.into_inner());
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("en")
        || trimmed.eq_ignore_ascii_case("english")
    {
        st.active_code = "en".to_owned();
        st.active_idx = None;
        IS_ENGLISH.store(true, Ordering::Release);
        IS_TURKISH.store(false, Ordering::Release);
        IS_RTL.store(false, Ordering::Release);
        return true;
    }
    if let Some(idx) = find_pack_index(&st.packs, trimmed) {
        let code = st.packs[idx].code.clone();
        IS_TURKISH.store(is_turkish_code(&code), Ordering::Release);
        IS_RTL.store(is_rtl_code(&code), Ordering::Release);
        st.active_code = code;
        st.active_idx = Some(idx);
        IS_ENGLISH.store(false, Ordering::Release);
        return true;
    }
    if is_english_us_code(trimmed) {
        st.active_code = "en".to_owned();
        st.active_idx = None;
        IS_ENGLISH.store(true, Ordering::Release);
        IS_TURKISH.store(false, Ordering::Release);
        IS_RTL.store(false, Ordering::Release);
        return true;
    }
    false
}

/// Returns `true` when the built-in English `0.00 ms` fast path is active.
#[inline]
pub fn is_english() -> bool {
    IS_ENGLISH.load(Ordering::Relaxed)
}

/// Returns `true` when Turkish locale-aware uppercasing (`'i' -> 'İ'`, `'ı' -> 'I'`) is active.
#[inline]
pub fn uses_turkish_casing() -> bool {
    IS_TURKISH.load(Ordering::Relaxed)
}

/// Converts a UI label to uppercase, honoring Turkish dotted/dotless I (`'i' -> 'İ'`, `'ı' -> 'I'`)
/// whenever a `tr` / `tr-TR` pack is active.
pub fn to_ui_uppercase(s: &str) -> String {
    if !uses_turkish_casing() {
        return s.to_uppercase();
    }
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'i' => out.push('İ'),
            'ı' => out.push('I'),
            _ => {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
            }
        }
    }
    out
}

/// Returns the active language code (e.g. `"en"`, `"pt-BR"`, `"fr-FR"`, `"es-ES"`, `"tr-TR"`).
pub fn active_language() -> String {
    if IS_ENGLISH.load(Ordering::Relaxed) {
        return "en".to_owned();
    }
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    st.active_code.clone()
}

/// Returns the display name of the active language (e.g. `"English"`, `"Português (BR)"`).
pub fn active_language_name() -> String {
    if IS_ENGLISH.load(Ordering::Relaxed) {
        return "English".to_owned();
    }
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    st.active_idx
        .and_then(|i| st.packs.get(i))
        .map_or_else(|| "English".to_owned(), |p| p.name.clone())
}

/// Returns all available languages as `(code, display_name)` pairs with built-in
/// `("en", "English")` always first, followed by loaded external packs sorted by code.
pub fn available_languages() -> Vec<(String, String)> {
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::with_capacity(1 + st.packs.len());
    out.push(("en".to_owned(), "English".to_owned()));
    for p in &st.packs {
        out.push((p.code.clone(), p.name.clone()));
    }
    out
}

/// Folds `text` for menu search: lowercase, without the invisible direction marks that
/// right-to-left packs put in their strings (`U+200E`, `U+200F`, `U+202A..=U+202E`,
/// `U+2066..=U+2069`) and without zero-width non-joiners (`U+200C`), so a query matches a
/// translation whether it was typed with a half-space, a space-less join or none; Arabic Yeh and
/// Kaf (`U+064A`, `U+0643`) count as the Persian ones (`U+06CC`, `U+06A9`).
pub fn search_fold(text: &str) -> String {
    text.chars()
        .filter(|&c| !matches!(c, '\u{200C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .map(|c| match c {
            '\u{064A}' => '\u{06CC}',
            '\u{0643}' => '\u{06A9}',
            other => other,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Translates a UI string key using the active language pack.
///
/// When English (`"en"`) is active, returns `Cow::Borrowed(key)` immediately via a single
/// relaxed `AtomicBool` load (`0.00 ms` overhead).
#[inline]
pub fn tr(key: &str) -> Cow<'_, str> {
    if IS_ENGLISH.load(Ordering::Relaxed) || key.is_empty() {
        return Cow::Borrowed(key);
    }
    tr_slow(key)
}

fn is_all_caps_phrase(s: &str) -> bool {
    let mut letters = 0usize;
    for ch in s.chars() {
        if ch.is_alphabetic() {
            if !ch.is_uppercase() {
                return false;
            }
            letters += 1;
        }
    }
    letters >= 2
}

fn lookup_in_pack(pack: &LanguagePack, key: &str) -> Option<String> {
    if let Some(exact) = pack.strings.get(key) {
        return Some(exact.clone());
    }
    let lower = key.to_lowercase();
    if let Some(ci) = pack.strings_ci.get(&lower) {
        return Some(if is_all_caps_phrase(key) {
            to_ui_uppercase(ci)
        } else {
            ci.clone()
        });
    }
    None
}

/// Splits `key` into a number-free form, with each number (`7`, `1,000`, `2.5`) written as `0`, and
/// the numbers it took out, in order. Returns `None` when `key` has no number.
fn zero_numbers(key: &str) -> Option<(String, Vec<&str>)> {
    let bytes = key.as_bytes();
    let mut out = String::with_capacity(key.len());
    let mut nums = Vec::new();
    let mut i = 0;
    let mut last = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut end = i + 1;
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || matches!(bytes[j], b',' | b'.')) {
                if bytes[j].is_ascii_digit() {
                    end = j + 1;
                }
                j += 1;
            }
            out.push_str(&key[last..start]);
            out.push('0');
            nums.push(&key[start..end]);
            last = end;
            i = end;
        } else {
            i += 1;
        }
    }
    if nums.is_empty() {
        return None;
    }
    out.push_str(&key[last..]);
    Some((out, nums))
}

/// Puts `numbers`, in order, in place of the standalone `0`s of a translation found under a
/// number-free key (`"Livery #0"`, `"0 Clips"`). Returns `None` unless the translation has exactly
/// one standalone `0` per number.
fn fill_zeros(translated: &str, numbers: &[&str]) -> Option<String> {
    let chars: Vec<char> = translated.chars().collect();
    let zeros: Vec<usize> = (0..chars.len())
        .filter(|&i| {
            chars[i] == '0'
                && !(i > 0 && chars[i - 1].is_ascii_digit())
                && !chars.get(i + 1).is_some_and(char::is_ascii_digit)
        })
        .collect();
    if zeros.len() != numbers.len() {
        return None;
    }
    let mut out = String::with_capacity(translated.len() + 8);
    let mut last = 0;
    for (&at, num) in zeros.iter().zip(numbers) {
        out.extend(&chars[last..at]);
        out.push_str(num);
        last = at + 1;
    }
    out.extend(&chars[last..]);
    Some(out)
}

/// Looks `key` up with its numbers written as `0`, so one entry covers every value of a text built
/// with numbers (`"Livery #0"` for `"Livery #12"`; `"0 Clips"` for `"141 Clips"`).
fn lookup_numbered(pack: &LanguagePack, key: &str) -> Option<String> {
    let (zeroed, numbers) = zero_numbers(key)?;
    if zeroed == key {
        return None;
    }
    let hit = lookup_in_pack(pack, &zeroed)?;
    // Left in English (value = key): let the other rules translate the text piece by piece.
    if hit == zeroed {
        return None;
    }
    fill_zeros(&hit, &numbers)
}

fn translate_paren_inner(pack: &LanguagePack, inner: &str, depth: u8) -> Option<String> {
    if inner.is_empty() || depth >= 3 {
        return None;
    }
    if let Some(hit) = lookup_in_pack(pack, inner) {
        return Some(hit);
    }
    // Pipe-separated compound parenthesized tags: e.g. `"42 Slots | 3 Applied"` or `"12 | Female"`.
    if inner.contains(" | ") {
        let mut any = false;
        let parts: Vec<String> = inner
            .split(" | ")
            .map(|seg| {
                if let Some(tr) = translate_paren_inner(pack, seg.trim(), depth + 1) {
                    any = true;
                    tr
                } else {
                    seg.trim().to_owned()
                }
            })
            .collect();
        if any {
            return Some(parts.join(" | "));
        }
    }
    // Dynamic counter suffixes inside parens: e.g. `"0 Found"`, `"12 LIVE"`, `"3 Active"`,
    // `"15 / 214 Shown"`, `"120 Tattoos"`, `"27 Sliders"`, `"141 Clips"`, `"152 Spots"`.
    if let Some(sp) = inner.rfind(' ') {
        let head = inner[..sp].trim();
        let tail = inner[sp + 1..].trim();
        let head_is_num = !head.is_empty()
            && head.bytes().all(|b| {
                b.is_ascii_digit()
                    || matches!(b, b'#' | b'+' | b',' | b'.' | b'/' | b' ' | b'-')
            })
            && head.bytes().any(|b| b.is_ascii_digit());
        if head_is_num && !tail.is_empty() {
            // A pack may translate the whole counter with `0` standing for the number (`"0 Clips"`),
            // for languages whose noun form depends on the number (Persian, Turkish: a singular
            // noun after a count; Russian: agreement).
            if let Some(whole) = lookup_numbered(pack, inner) {
                return Some(whole);
            }
            if let Some(tail_hit) = lookup_in_pack(pack, tail) {
                return Some(format!("{head} {tail_hit}"));
            }
        }
    }
    // Mod number tag: e.g. `"Mod 24"` -> `"<Mod> 24"`.
    if let Some(sp) = inner.find(' ') {
        let head = &inner[..sp];
        let tail = inner[sp + 1..].trim();
        if head.eq_ignore_ascii_case("Mod")
            && !tail.is_empty()
            && tail.bytes().all(|b| b.is_ascii_digit())
            && let Some(mod_hit) = lookup_in_pack(pack, "Mod")
        {
            return Some(format!("{mod_hit} {tail}"));
        }
    }
    None
}

fn translate_phrase(pack: &LanguagePack, key: &str, depth: u8) -> Option<String> {
    if key.is_empty() || depth >= 3 {
        return None;
    }

    // 1. Direct exact or case-insensitive lookup, then the same with every number written as `0`
    //    (one entry such as `"Livery #0"` or `"Add $0"` then covers every value).
    if let Some(hit) = lookup_in_pack(pack, key) {
        return Some(hit);
    }
    if let Some(hit) = lookup_numbered(pack, key) {
        return Some(hit);
    }
    if let Some(hit) = lookup_template(pack, key, depth) {
        return Some(hit);
    }

    // 2. Classic section breaks formatted as `"--- Section Title ---"` or `"---Title---"`.
    let trimmed = key.trim();
    if trimmed.starts_with('-') && trimmed.ends_with('-') {
        let inner = trimmed.trim_matches('-').trim();
        if !inner.is_empty()
            && let Some(hit) = translate_phrase(pack, inner, depth + 1)
        {
            return Some(format!("--- {hit} ---"));
        }
    }

    // 2b. Top-level pipe-separated status tags: e.g. `"Offline | Detecting..."` or `"Offline | Open NAT"`.
    if key.contains(" | ") {
        let mut any = false;
        let parts: Vec<String> = key
            .split(" | ")
            .map(|seg| {
                if let Some(tr) = translate_phrase(pack, seg.trim(), depth + 1) {
                    any = true;
                    tr
                } else {
                    seg.trim().to_owned()
                }
            })
            .collect();
        if any {
            return Some(parts.join(" | "));
        }
    }

    // 3. Dynamic parenthesized counters & account/context suffixes:
    //    - `"Saved Outfits & Body (3)"`, `"PLAYABLE SKINS (2714)"`, `"Balanced (0)"`
    //    - `"Scan / Refresh Live Engine Stats (0 Found)"`, `"STORY MODE OUTFITS (0 LIVE)"`
    //    - `"Zero Out Account (Pocket Cash)"`, `"Add $1,000,000 (Wallet / Bank)"`, `"Auto (Current Ped)"`
    if key.ends_with(')')
        && let Some(idx) = key.rfind(" (")
    {
        let prefix = &key[..idx];
        let inner = &key[idx + 2..key.len() - 1];
        if !prefix.is_empty() && !inner.is_empty() {
            let p_hit = translate_phrase(pack, prefix, depth + 1);
            let i_hit = translate_paren_inner(pack, inner, depth + 1);
            let first_inner = inner.as_bytes()[0];
            let numeric_inner =
                first_inner.is_ascii_digit() || first_inner == b'#' || first_inner == b'+';
            if p_hit.is_some() || i_hit.is_some() {
                if p_hit.is_some() || i_hit.is_some() || numeric_inner {
                    return Some(format!(
                        "{} ({})",
                        p_hit.as_deref().unwrap_or(prefix),
                        i_hit.as_deref().unwrap_or(inner)
                    ));
                }
            }
        }
    }

    // 3b. Dynamic parenthesized suffix followed by `"..."`, e.g. `"Join by Address ([::1]:7788)..."`.
    if let Some(stem) = key.strip_suffix("...")
        && stem.ends_with(')')
        && let Some(hit) = translate_phrase(pack, stem, depth + 1)
    {
        return Some(format!("{hit}..."));
    }

    // 4. Dynamic cash amount labels (`"Add $1,000,000"`, `"Remove $10,000"`).
    for (pfx, tok) in [("Add $", "Add"), ("Remove $", "Remove")] {
        if let Some(rest) = key.strip_prefix(pfx)
            && !rest.is_empty()
            && let Some(hit) = lookup_in_pack(pack, tok)
        {
            return Some(format!("{hit} ${rest}"));
        }
    }

    // 5. Dynamic action / status prefixes (`Pin: <label>`, `Unpin: <label>`, `Become: <name>`,
    //    `Spawn <name>`, `Shut/Open/Break <door>`, `2nd: <color>`, `Chat: <msg>`, `Lv. <n> / 5`,
    //    `Preset #<n>`, `Vehicle Extra #<n>`, `Outfit Reroll #<n>`, `Page <n>/<m>`).
    for (pfx, tok, sep) in [
        ("Pin: ", "Pin", ": "),
        ("Unpin: ", "Unpin", ": "),
        ("Become: ", "Become", ": "),
        ("2nd: ", "2nd:", " "),
        ("Chat: ", "Chat", ": "),
        ("Lv. ", "Lv.", " "),
        ("Preset #", "Preset", " #"),
        ("Vehicle Extra #", "Vehicle Extra", " #"),
        ("Outfit Reroll #", "Outfit Reroll", " #"),
        ("Page ", "Page", " "),
        ("Use Relay: ", "Use Relay:", " "),
        ("Clipboard: ", "Clipboard", ": "),
        ("Host: ", "Host", ": "),
    ] {
        if let Some(rest) = key.strip_prefix(pfx)
            && !rest.is_empty()
            && let Some(hit) = lookup_in_pack(pack, tok)
        {
            let rest_tr = translate_phrase(pack, rest, depth + 1);
            let final_rest = rest_tr.as_deref().unwrap_or(rest);
            return Some(format!("{hit}{sep}{final_rest}"));
        }
    }
    for (pfx, tok) in [
        ("Spawn ", "Spawn"),
        ("Shut ", "Shut"),
        ("Open ", "Open"),
        ("Break ", "Break"),
        ("Teleport to ", "Teleport to"),
        ("Kick ", "Kick"),
        ("Ban (IP) ", "Ban (IP)"),
    ] {
        if let Some(rest) = key.strip_prefix(pfx)
            && !rest.is_empty()
            && let Some(hit) = lookup_in_pack(pack, tok)
        {
            let rest_tr = translate_phrase(pack, rest, depth + 1);
            let final_rest = rest_tr.as_deref().unwrap_or(rest);
            return Some(format!("{hit} {final_rest}"));
        }
    }

    None
}

fn tr_slow(key: &str) -> Cow<'_, str> {
    let st = state_lock().read().unwrap_or_else(|e| e.into_inner());
    let Some(pack) = st.active_idx.and_then(|i| st.packs.get(i)) else {
        return Cow::Borrowed(key);
    };

    if let Some(hit) = translate_phrase(pack, key, 0) {
        return Cow::Owned(hit);
    }

    Cow::Borrowed(key)
}

const MAX_LANGUAGE_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LANGUAGE_PACKS: usize = 64;

fn scan_language_dir(dir: &Path) -> Vec<LanguagePack> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut packs: Vec<LanguagePack> = Vec::new();
    for entry in entries.flatten() {
        if packs.len() >= MAX_LANGUAGE_PACKS {
            break;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if !is_json {
            continue;
        }
        if entry
            .metadata()
            .map(|m| m.len() > MAX_LANGUAGE_FILE_BYTES)
            .unwrap_or(false)
        {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(pack) = parse_language_pack(&raw, stem) {
            // Keep built-in "en" reserved for the zero-overhead fast path and dedupe by code.
            // Also skip unmodified identity `en-US.json` master templates (all `k == v`) so the
            // bundled translator reference file adds zero duplicate menu entry & zero RAM cost,
            // while still loading `en-US.json` if a user edits any custom English override!
            if pack.code.eq_ignore_ascii_case("en")
                || pack.code.eq_ignore_ascii_case("english")
                || (is_english_us_code(&pack.code)
                    && pack.strings.iter().all(|(k, v)| k == v))
            {
                continue;
            }
            if let Some(existing) = packs
                .iter_mut()
                .find(|p| p.code.eq_ignore_ascii_case(&pack.code))
            {
                *existing = pack;
            } else {
                packs.push(pack);
            }
        }
    }
    packs.sort_by(|a, b| a.code.to_ascii_lowercase().cmp(&b.code.to_ascii_lowercase()));
    packs
}

// ============================================================================
// Self-contained zero-dependency UTF-8 JSON parser for language packs
// ============================================================================

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        // Strip optional UTF-8 BOM (Windows PowerShell `Set-Content -Encoding UTF8` writes it).
        let clean = src.strip_prefix('\u{FEFF}').unwrap_or(src);
        Self {
            bytes: clean.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn consume(&mut self, expected: u8) -> bool {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        if self.pos + 4 > self.bytes.len() {
            return None;
        }
        let mut val = 0u16;
        for i in 0..4 {
            let b = self.bytes[self.pos + i];
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return None,
            };
            val = (val << 4) | d;
        }
        self.pos += 4;
        Some(val)
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.consume(b'"') {
            return None;
        }
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Some(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos)?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let u1 = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&u1) {
                            if self.bytes.get(self.pos) == Some(&b'\\')
                                && self.bytes.get(self.pos + 1) == Some(&b'u')
                            {
                                self.pos += 2;
                                let u2 = self.parse_hex4()?;
                                if (0xDC00..=0xDFFF).contains(&u2) {
                                    let cp = 0x10000
                                        + (((u1 as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00));
                                    if let Some(ch) = char::from_u32(cp) {
                                        out.push(ch);
                                    }
                                }
                            }
                        } else if let Some(ch) = char::from_u32(u1 as u32) {
                            out.push(ch);
                        }
                    }
                    _ => return None,
                }
            } else {
                // Copy a contiguous run of raw UTF-8 bytes directly (valid UTF-8 since `bytes` came from `&str`).
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && self.bytes[self.pos] != b'"'
                    && self.bytes[self.pos] != b'\\'
                {
                    self.pos += 1;
                }
                let slice = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                out.push_str(slice);
            }
        }
        None
    }

    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth >= 32 {
            return None;
        }
        match self.peek()? {
            b'"' => {
                let _ = self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Some(());
                }
                loop {
                    let _ = self.parse_string()?;
                    if !self.consume(b':') {
                        return None;
                    }
                    self.skip_value(depth + 1)?;
                    if self.consume(b',') {
                        continue;
                    }
                    if self.consume(b'}') {
                        return Some(());
                    }
                    return None;
                }
            }
            b'[' => {
                self.pos += 1;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Some(());
                }
                loop {
                    self.skip_value(depth + 1)?;
                    if self.consume(b',') {
                        continue;
                    }
                    if self.consume(b']') {
                        return Some(());
                    }
                    return None;
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Some(())
                } else {
                    None
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Some(())
                } else {
                    None
                }
            }
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Some(())
                } else {
                    None
                }
            }
            b'-' | b'0'..=b'9' => {
                while self.pos < self.bytes.len() {
                    match self.bytes[self.pos] {
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9' => self.pos += 1,
                        _ => break,
                    }
                }
                Some(())
            }
            _ => None,
        }
    }

    fn parse_string_map(&mut self) -> Option<HashMap<String, String>> {
        if !self.consume(b'{') {
            return None;
        }
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(map);
        }
        loop {
            let k = self.parse_string()?;
            if !self.consume(b':') {
                return None;
            }
            if self.peek() == Some(b'"') {
                let v = self.parse_string()?;
                if !k.is_empty() && !v.is_empty() {
                    map.insert(k, v);
                }
            } else {
                self.skip_value(0)?;
            }
            if self.consume(b',') {
                // Allow trailing comma gracefully before closing brace.
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Some(map);
                }
                continue;
            }
            if self.consume(b'}') {
                return Some(map);
            }
            return None;
        }
    }
}

fn parse_language_pack(src: &str, fallback_code: &str) -> Option<LanguagePack> {
    let mut p = JsonParser::new(src);
    if !p.consume(b'{') {
        return None;
    }
    let mut code = String::new();
    let mut name = String::new();
    let mut strings: HashMap<String, String> = HashMap::new();

    if p.peek() != Some(b'}') {
        loop {
            let key = p.parse_string()?;
            if !p.consume(b':') {
                return None;
            }
            match key.as_str() {
                "code" if p.peek() == Some(b'"') => {
                    code = p.parse_string()?.trim().to_owned();
                }
                "name" if p.peek() == Some(b'"') => {
                    name = p.parse_string()?.trim().to_owned();
                }
                "strings" if p.peek() == Some(b'{') => {
                    strings = p.parse_string_map()?;
                }
                _ => {
                    p.skip_value(0)?;
                }
            }
            if p.consume(b',') {
                if p.peek() == Some(b'}') {
                    break;
                }
                continue;
            }
            if p.consume(b'}') {
                break;
            }
            return None;
        }
    }

    if code.is_empty() {
        code = fallback_code.trim().to_owned();
    }
    if code.is_empty() {
        return None;
    }
    if name.is_empty() {
        name = code.clone();
    }

    let mut strings_ci = HashMap::with_capacity(strings.len());
    for (k, v) in &strings {
        strings_ci.entry(k.to_lowercase()).or_insert_with(|| v.clone());
    }
    let mut templates: Vec<TextTemplate> = strings
        .iter()
        // An entry left in English (value = key) is skipped, so a text the pack already
        // translates piece by piece (`"--- … ---"`, `"(42 Slots | 3 Applied)"`) keeps doing so.
        .filter(|(k, v)| k != v)
        .filter_map(|(k, v)| {
            let (parts, slots) = parse_template(k)?;
            Some(TextTemplate { parts, slots, translation: v.clone() })
        })
        .collect();
    // The most specific (longest fixed text) first, then by key, so matching never depends on
    // the hash map's order.
    templates.sort_by(|a, b| {
        let fixed = |t: &TextTemplate| t.parts.iter().map(String::len).sum::<usize>();
        fixed(b).cmp(&fixed(a)).then_with(|| a.parts.cmp(&b.parts))
    });

    Some(LanguagePack {
        code,
        name,
        strings,
        strings_ci,
        templates,
    })
}

#[cfg(test)]
static I18N_TEST_GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
thread_local! {
    static HOLDS_I18N_TEST_LOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
pub(crate) struct I18nTestGuard(Option<std::sync::MutexGuard<'static, ()>>);

#[cfg(test)]
impl Drop for I18nTestGuard {
    fn drop(&mut self) {
        if self.0.is_some() {
            HOLDS_I18N_TEST_LOCK.with(|c| c.set(false));
        }
    }
}

#[cfg(test)]
fn acquire_i18n_lock_if_not_held() -> I18nTestGuard {
    if HOLDS_I18N_TEST_LOCK.with(|c| c.get()) {
        I18nTestGuard(None)
    } else {
        let g = I18N_TEST_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        HOLDS_I18N_TEST_LOCK.with(|c| c.set(true));
        I18nTestGuard(Some(g))
    }
}

/// Serializes cross-module unit tests that mutate global `i18n` state (including indirect
/// `MenyooState::new()` calls on other test threads) so parallel `cargo test` never races.
#[cfg(test)]
pub(crate) fn test_lock() -> I18nTestGuard {
    acquire_i18n_lock_if_not_held()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraph_direction_by_first_strong_character() {
        assert!(starts_rtl("سرعت 2x") && !starts_ltr("سرعت 2x"));
        assert!(starts_ltr("Rainbomizer") && !starts_rtl("Rainbomizer"));
        assert!(starts_rtl("\u{200F}FOV عمودی") && starts_ltr("\u{200E}٬ abc"));
        // Numbers and signs alone are neither: they follow the menu's direction.
        assert!(!starts_ltr("1,000 / 25") && !starts_rtl("1,000 / 25"));
        // The Arabic comma is not a letter of either direction.
        assert!(starts_ltr("\u{060C} Xbox"));
    }

    fn make_temp_stuff(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "menyoo_i18n_test_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("languages")).unwrap();
        dir
    }

    #[test]
    fn english_bypass_and_multilang_packs_roundtrip() {
        let _lock = test_lock();
        let root = make_temp_stuff("roundtrip");
        let lang_dir = root.join("languages");

        // Write PT-BR with UTF-8 BOM + accents, FR-FR with \uXXXX escapes, ES-ES standard UTF-8,
        // plus a corrupt JSON file to prove graceful resilience.
        std::fs::write(
            lang_dir.join("pt-BR.json"),
            "\u{FEFF}{\n  \"code\": \"pt-BR\",\n  \"name\": \"Português (BR)\",\n  \"version\": 1,\n  \"strings\": {\n    \"Main Menu\": \"Menu Principal\",\n    \"Player Options\": \"Opções do Jogador\",\n    \"Core Features\": \"Recursos Principais\",\n    \"Saved Outfits\": \"Trajes Salvos\",\n    \"Select\": \"Selecionar\",\n    \"Back\": \"Voltar\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            lang_dir.join("fr-FR.json"),
            "{\n  \"code\": \"fr-FR\",\n  \"name\": \"Fran\\u00e7ais\",\n  \"strings\": {\n    \"Main Menu\": \"Menu Principal\",\n    \"Player Options\": \"Options du Joueur\",\n    \"Back\": \"Retour\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(
            lang_dir.join("es-ES.json"),
            "{\n  \"code\": \"es-ES\",\n  \"name\": \"Español\",\n  \"strings\": {\n    \"Main Menu\": \"Menú Principal\",\n    \"Player Options\": \"Opciones del Jugador\",\n    \"Back\": \"Volver\"\n  }\n}\n",
        )
        .unwrap();
        std::fs::write(lang_dir.join("broken.json"), "{ invalid json !!!").unwrap();

        // 1. Default English: 0.00ms atomic bypass returns Cow::Borrowed!
        init_languages(&root, "en");
        assert!(is_english());
        assert_eq!(active_language(), "en");
        assert_eq!(active_language_name(), "English");
        assert!(matches!(tr("Player Options"), Cow::Borrowed("Player Options")));

        let avail = available_languages();
        assert_eq!(avail.len(), 4);
        assert_eq!(avail[0], ("en".to_owned(), "English".to_owned()));
        assert_eq!(avail[1], ("es-ES".to_owned(), "Español".to_owned()));
        assert_eq!(avail[2], ("fr-FR".to_owned(), "Français".to_owned()));
        assert_eq!(avail[3], ("pt-BR".to_owned(), "Português (BR)".to_owned()));

        // 2. Switch to PT-BR (case-insensitive code match) & verify exact, ALL-CAPS, breaks, counts, fallback.
        assert!(set_language("pt-br"));
        assert!(!is_english());
        assert_eq!(active_language(), "pt-BR");
        assert_eq!(active_language_name(), "Português (BR)");
        assert_eq!(tr("Player Options").as_ref(), "Opções do Jogador");
        assert_eq!(tr("PLAYER OPTIONS").as_ref(), "OPÇÕES DO JOGADOR");
        assert_eq!(tr("--- Core Features ---").as_ref(), "--- Recursos Principais ---");
        assert_eq!(tr("Saved Outfits (3)").as_ref(), "Trajes Salvos (3)");
        assert_eq!(tr("Select").as_ref(), "Selecionar");
        assert!(matches!(tr("Untranslated Model XYZ"), Cow::Borrowed("Untranslated Model XYZ")));

        // 3. Switch to FR-FR & ES-ES.
        assert!(set_language("fr-FR"));
        assert_eq!(tr("Player Options").as_ref(), "Options du Joueur");
        assert_eq!(tr("Back").as_ref(), "Retour");

        assert!(set_language("es-ES"));
        assert_eq!(tr("Main Menu").as_ref(), "Menú Principal");
        assert_eq!(tr("Player Options").as_ref(), "Opciones del Jugador");

        // 4. Unknown language rejected cleanly without altering active pack.
        assert!(!set_language("zz-ZZ"));
        assert_eq!(active_language(), "es-ES");

        // 5. Switch back to English -> 0.00ms bypass restored!
        assert!(set_language("en"));
        assert!(is_english());
        assert!(!uses_turkish_casing());
        assert!(matches!(tr("Main Menu"), Cow::Borrowed("Main Menu")));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v319_turkish_pack_and_dotted_i_uppercase() {
        let _lock = test_lock();
        let root = make_temp_stuff("turkish");
        let lang_dir = root.join("languages");

        std::fs::write(
            lang_dir.join("tr-TR.json"),
            "{\n  \"code\": \"tr-TR\",\n  \"name\": \"Türkçe\",\n  \"strings\": {\n    \"Main Menu\": \"Ana Menü\",\n    \"Player Options\": \"Oyuncu Seçenekleri\",\n    \"Weapon Options\": \"Silah Seçenekleri\",\n    \"Saved Outfits\": \"Kayıtlı Kıyafetler\",\n    \"Core Features\": \"Temel Özellikler\"\n  }\n}\n",
        )
        .unwrap();

        init_languages(&root, "tr-TR");
        assert!(!is_english());
        assert!(uses_turkish_casing());
        assert_eq!(active_language(), "tr-TR");
        assert_eq!(active_language_name(), "Türkçe");
        assert_eq!(tr("Main Menu").as_ref(), "Ana Menü");
        // Dotted/dotless Turkish uppercase: 'i' -> 'İ', 'ı' -> 'I', 'ç' -> 'Ç', 'ğ' -> 'Ğ', 'ş' -> 'Ş'
        assert_eq!(tr("PLAYER OPTIONS").as_ref(), "OYUNCU SEÇENEKLERİ");
        assert_eq!(tr("WEAPON OPTIONS").as_ref(), "SİLAH SEÇENEKLERİ");
        assert_eq!(tr("SAVED OUTFITS").as_ref(), "KAYITLI KIYAFETLER");
        assert_eq!(tr("--- Core Features ---").as_ref(), "--- Temel Özellikler ---");
        assert_eq!(tr("Saved Outfits (5)").as_ref(), "Kayıtlı Kıyafetler (5)");
        assert_eq!(to_ui_uppercase("ışık & görüş & bilgi"), "IŞIK & GÖRÜŞ & BİLGİ");

        // Switching back to English clears Turkish casing flag cleanly.
        assert!(set_language("en"));
        assert!(is_english());
        assert!(!uses_turkish_casing());
        assert_eq!(to_ui_uppercase("info"), "INFO");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v322_identity_en_us_template_bypass_and_modified_override() {
        let _lock = test_lock();
        let root = make_temp_stuff("en_us_template");
        let lang_dir = root.join("languages");

        // 1. Unmodified identity `en-US.json` master template -> skipped (zero duplicate menu
        //    entry, 0.00 ms IS_ENGLISH fast path preserved, `set_language("en-US")` -> `"en"`).
        std::fs::write(
            lang_dir.join("en-US.json"),
            "{\n  \"code\": \"en-US\",\n  \"name\": \"English (Master Template)\",\n  \"strings\": {\n    \"Main Menu\": \"Main Menu\",\n    \"Player Options\": \"Player Options\"\n  }\n}\n",
        )
        .unwrap();

        init_languages(&root, "en-US");
        assert!(is_english());
        assert_eq!(active_language(), "en");
        assert_eq!(available_languages(), vec![("en".to_owned(), "English".to_owned())]);
        assert!(matches!(tr("Main Menu"), Cow::Borrowed("Main Menu")));
        assert!(set_language("en-US"));
        assert!(is_english());
        assert_eq!(active_language(), "en");

        // 2. Modified `en-US.json` (at least one `k != v`) -> loaded as custom override!
        std::fs::write(
            lang_dir.join("en-US.json"),
            "{\n  \"code\": \"en-US\",\n  \"name\": \"English (Custom)\",\n  \"strings\": {\n    \"Main Menu\": \"Custom Hub\",\n    \"Player Options\": \"Player Options\"\n  }\n}\n",
        )
        .unwrap();

        init_languages(&root, "en-US");
        assert!(!is_english());
        assert_eq!(active_language(), "en-US");
        assert_eq!(tr("Main Menu").as_ref(), "Custom Hub");
        assert_eq!(available_languages().len(), 2);
        assert!(set_language("en"));
        assert!(is_english());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v332_dynamic_i18n_patterns_for_issue_36() {
        let _lock = test_lock();
        let root = make_temp_stuff("v332_issue36");
        let lang_dir = root.join("languages");
        // Load our real repository `zh-CN.json` pack to prove live end-to-end coverage!
        let zh_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/languages/zh-CN.json");
        std::fs::copy(&zh_src, lang_dir.join("zh-CN.json")).unwrap();

        init_languages(&root, "zh-CN");
        assert!(!is_english());
        assert_eq!(active_language(), "zh-CN");

        // Static + dynamic labels reported in GitHub issue #36 MUST translate cleanly!
        let cases = [
            "Copy Current Ped Model Hash",
            "Scan Live Playable Ped Skins",
            "Search Skins...",
            "Search Animals...",
            "Scan Live Animal Models",
            "Scan Live Story Outfits (MetaPed)",
            "Search Outfits...",
            "Not Scanned",
            "Auto (Current Ped)",
            "Turbo Tuning (Mod 24)",
            "Nitrous System (Mod 23)",
            "Xenon Headlights (Mod 28)",
            "Hydraulics Kit (Mod 27)",
            "Fire Retardant (Mod 29)",
            "Custom Tire Smoke (Mod 26)",
            "Saved Outfits & Body (0)",
            "--- STORY MODE OUTFITS (0 LIVE) ---",
            "--- PLAYABLE SKINS (2714) ---",
            "Scan / Refresh Live Engine Stats (0 Found)",
            "Browse All Live Engine Stats (0)",
            "Balanced (0)",
            "Add $1,000,000 (Pocket Cash)",
            "Remove $1,000 (Wallet / Bank)",
            "Zero Out Account (Savings / Safe)",
            "Set Exact Cash... (Pocket Cash)",
            "Become: Story Character",
            "Spawn Dancer",
            "Shut Front Left (Driver)",
            "2nd: Sunset Neon",
            "Lv. 3 / 5",
            "Preset #0",
            "Vehicle Extra #1",
            "Join by Address ([::1]:7788)...",
            "---Live Vehicle Mod Categories (42 Slots | 3 Applied)---",
            "Controller Open Combo",
            "Live Engine Cash Cap",
            "Pin: FreeCam Keybinds",
            "Unpin: God Mode",
            "Auto",
            "0 Pinned",
        ];
        for s in cases {
            let out = tr(s);
            assert_ne!(
                out.as_ref(),
                s,
                "expected zh-CN translation for `{s}`, got untranslated English"
            );
        }

        assert!(set_language("en"));
        assert!(is_english());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v343_italian_language_pack_roundtrip() {
        let _lock = test_lock();
        let root = make_temp_stuff("v343_it_it");
        let lang_dir = root.join("languages");
        let it_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/languages/it-IT.json");
        std::fs::copy(&it_src, lang_dir.join("it-IT.json")).expect("copy it-IT.json");

        // Short code ("it"), full locale ("it-IT"), and native name ("Italiano") all resolve cleanly!
        init_languages(&root, "it");
        assert!(!is_english());
        assert!(!uses_turkish_casing());
        assert_eq!(active_language(), "it-IT");
        assert_eq!(active_language_name(), "Italiano");
        assert!(available_languages().iter().any(|(c, n)| c == "it-IT" && n == "Italiano"));

        assert!(set_language("en"));
        assert!(is_english());
        assert!(set_language("Italiano"));
        assert_eq!(active_language(), "it-IT");
        assert!(set_language("it-IT"));
        assert_eq!(active_language(), "it-IT");

        let cases = [
            "Main Menu",
            "Player Options",
            "Vehicle Options",
            "Weapon Options",
            "Settings",
            "Remember Last Menu Location",
            "Controller Support (Restart)",
            "Controller Passthrough While Open",
            "Ultrawide Edge",
            "16:9 Safe Edge",
            "Full Screen Edge",
            "Auto Weather Cycle",
            "Auto-Claim Spawned Vehicles",
            "Speedometer In-Vehicle Only",
            "Confirm: Press Enter again...",
            "Saved Outfits (3)",
            "Pin Karma to Selected Level",
            "Saved Weapon Loadouts",
            "Reorder Favourites Mode",
            "Move Up/Dn",
            "Auto-Pilot Status",
            "Manual Transmission",
        ];
        for s in cases {
            let out = tr(s);
            assert_ne!(
                out.as_ref(),
                s,
                "expected it-IT translation for `{s}`, got untranslated English"
            );
        }

        assert!(set_language("en"));
        assert!(is_english());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v360_russian_language_pack_roundtrip() {
        let _lock = test_lock();
        let root = make_temp_stuff("v360_ru_ru");
        let lang_dir = root.join("languages");
        let ru_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("config/languages/ru-RU.json");
        std::fs::copy(&ru_src, lang_dir.join("ru-RU.json")).expect("copy ru-RU.json");

        // Short code ("ru"), full locale ("ru-RU"), and native name ("Русский (RU)") all resolve cleanly!
        init_languages(&root, "ru");
        assert!(!is_english());
        assert!(!uses_turkish_casing());
        assert_eq!(active_language(), "ru-RU");
        assert_eq!(active_language_name(), "Русский (RU)");
        assert!(
            available_languages()
                .iter()
                .any(|(c, n)| c == "ru-RU" && n == "Русский (RU)")
        );

        assert!(set_language("en"));
        assert!(is_english());
        assert!(set_language("Русский (RU)"));
        assert_eq!(active_language(), "ru-RU");
        assert!(set_language("ru-RU"));
        assert_eq!(active_language(), "ru-RU");

        let cases = [
            "Main Menu",
            "Search",
            "Search every option across all Menyoo submenus instantly (or press Ctrl+F)!",
            "Remember Last Page",
            "Reopens Menyoo at your exact last page & cursor row when closed with F7 / combo!",
            "Repair Combat Focus",
            "Repairs locked Combat Focus / Deadeye bar & restores full focus charge cleanly!",
            "Custom 3rd-Person Camera",
            "Disable Lens Flare",
            "Reset 3rd-Person Camera",
            "Player",
            "Vehicle",
            "Weapons",
            "Teleport",
            "World",
            "Spooner",
            "Online",
            "Camera",
            "Favourites",
            "Plugins",
            "Settings",
            "God Mode",
            "Emergency Lights & Siren",
            "Display Name",
            "Display Name Updated",
            "Saved Outfits (3)",
            "--- Quick Actions ---",
            "Developer Tools",
            "Auto (Best Ping)",
            "Manual Gearbox",
            "Auto-Drive Status",
            "Offline | Detecting...",
            "Health, wanted level, wardrobe, body, cash, inventory, animations & movement.",
            "Live Co-Op status, Direct P2P / Relay link badge, NAT type & ping!",
            "Auto picks lowest-ping region with automatic Direct P2P hole-punching!",
            "Chugged a Sprunk & topped off your gear. Health & car restored!",
            "Menyoo DX12 Overlay — Pure-Rust DirectX 12 Mod Menu",
            "God Mode ON — Native DPF_NotDamagedByAnything + health/armor lock.",
        ];
        for s in cases {
            let out = tr(s);
            assert_ne!(
                out.as_ref(),
                s,
                "expected ru-RU translation for `{s}`, got untranslated English"
            );
            assert!(
                out.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
                "expected Cyrillic characters in ru-RU translation for `{s}`, got `{out}`"
            );
        }
        assert_eq!(tr("Offline | Detecting...").as_ref(), "Офлайн | Определение...");

        // Verify ALL-CAPS Cyrillic uppercasing works cleanly too (e.g., menu header titles).
        let upper_menu = tr("MAIN MENU");
        assert!(upper_menu.chars().any(|c| ('\u{0410}'..='\u{042F}').contains(&c) || c == 'Ё'));

        assert!(set_language("en"));
        assert!(is_english());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn v350_wave4_seven_language_parity_and_clean_menu_keys() {
        let _lock = test_lock();
        let lang_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/languages");
        let locales = [
            "en-US", "de-DE", "es-ES", "fa-IR", "fr-FR", "it-IT", "pt-BR", "ru-RU", "tr-TR",
            "zh-CN", "zh-TW",
        ];
        let mut packs: Vec<(String, LanguagePack)> = Vec::new();
        let retired_tunnel = concat!("play", "it");
        for loc in locales {
            let path = lang_dir.join(format!("{loc}.json"));
            let raw = std::fs::read_to_string(&path).expect("read language pack");
            assert!(
                !raw.to_ascii_lowercase().contains(retired_tunnel),
                "{loc}.json must contain zero stale retired-tunnel references"
            );
            let pack = parse_language_pack(&raw, loc).expect("parse language pack");
            assert!(
                pack.strings.values().all(|v| !v.trim().is_empty()),
                "{loc}.json must have zero empty values"
            );
            packs.push((loc.to_owned(), pack));
        }

        // Exact 11/11 identical key sets across all packs!
        let ref_len = packs[0].1.strings.len();
        for (loc, pack) in &packs[1..] {
            assert_eq!(
                pack.strings.len(),
                ref_len,
                "{loc}.json key count {} != en-US.json {ref_len}",
                pack.strings.len()
            );
            for k in packs[0].1.strings.keys() {
                assert!(pack.strings.contains_key(k), "{loc}.json missing key {k:?}");
            }
        }

        // Every non-English pack translates core Wave 4 + Wave 5 menu keys cleanly!
        let required_keys = [
            "Teleport",
            "World",
            "Camera",
            "Developer Tools",
            "Unlock Bank & Workshops",
            "Delete Gun",
            "Teleport Gun",
            "Driving Aids",
            "Combat Mods",
            "Traffic & Peds",
            "Auto (Best Ping)",
            "Re-Ping All Regions",
            "Sync Story Wanted Level (Opt-In)",
            "Emergency Lights & Siren",
            "Display Name",
            "Display Name Updated",
            "Search",
            "Search every option across all Menyoo submenus instantly (or press Ctrl+F)!",
            "Remember Last Page",
            "Reopens Menyoo at your exact last page & cursor row when closed with F7 / combo!",
            "Repair Combat Focus",
            "Repairs locked Combat Focus / Deadeye bar & restores full focus charge cleanly!",
            "Custom 3rd-Person Camera",
            "Disable Lens Flare",
            "Reset 3rd-Person Camera",
            "No Gym Workout Cooldown",
            "Clear All Workout Cooldowns",
            "Prevent Shop & Safehouse Lockdown",
            "Remove All Weapons (Incl. Purchased)",
            "Lock Karma / Profile",
            "Teleport to Host's Objective",
            "Synced Vehicles Cap",
            "Synced NPCs Cap",
            "Active First-Person Mode",
            "Partner God Mode",
            "Wear Mode: Head + Hair Only",
            "Apply Custom Outfit Hash...",
            "Pause All Cheats",
        ];
        for (loc, pack) in &packs[1..] {
            for k in required_keys {
                let v = pack.strings.get(k).expect("required key present");
                assert_ne!(
                    v.as_str(),
                    k,
                    "{loc}.json left key {k:?} untranslated"
                );
            }
        }
    }

    #[test]
    fn numbered_template_and_context_keys() {
        let raw = r#"{"code":"xx-XX","name":"Test","strings":{
            "Livery #0":"Decal 0",
            "0 Clips":"0 clip",
            "Add $0":"0$ add",
            "Clear":"wipe",
            "Weather: Clear":"sunny sky",
            "Warped -> {}":"Went to {}",
            "Set weather: {}":"Weather now {}",
            "Saved \"{label}\" ({cnt} weapons)":"{cnt} weapons in \"{label}\"",
            "Slot #{} [{}]":"Place {} ({})",
            "ON":"on",
            "Home":"house",
            "Beach":"shore",
            "Animation Player":"Anim player"
        }}"#;
        let pack = parse_language_pack(raw, "xx-XX").expect("test pack");
        let t = |k: &str| translate_phrase(&pack, k, 0);

        // Numbers written as `0` in the key: one entry for every value, numbers kept whole.
        assert_eq!(t("Livery #12").as_deref(), Some("Decal 12"));
        assert_eq!(t("Add $1,000,000").as_deref(), Some("1,000,000$ add"));
        assert_eq!(t("Animation Player (141 Clips)").as_deref(), Some("Anim player (141 clip)"));
        assert_eq!(fill_zeros("0 of 0", &["3", "7"]).as_deref(), Some("3 of 7"));
        assert_eq!(fill_zeros("10 of 0", &["3"]).as_deref(), Some("10 of 3"));
        assert_eq!(fill_zeros("no zero", &["3"]), None);
        assert_eq!(zero_numbers("Mode 2.5 x 1,024"), Some(("Mode 0 x 0".to_owned(), vec!["2.5", "1,024"])));
        assert_eq!(zero_numbers("No digits"), None);

        // Templates: slots by name or by place, values translated when they are keys.
        assert_eq!(t("Warped -> Beach").as_deref(), Some("Went to shore"));
        // A key name in a slot is the name of a key, not a word (`Press HOME.`, `Bound to Home`).
        assert_eq!(t("Warped -> Home").as_deref(), Some("Went to Home"));
        assert_eq!(t("Slot #3 [ON]").as_deref(), Some("Place 3 (on)"));
        assert_eq!(
            t("Saved \"Night Run\" (12 weapons)").as_deref(),
            Some("12 weapons in \"Night Run\"")
        );
        // A weather name in a weather text uses its own key, not the command `Clear`.
        assert_eq!(t("Set weather: Clear").as_deref(), Some("Weather now sunny sky"));
        assert_eq!(t("Clear").as_deref(), Some("wipe"));
        assert_eq!(t("Warped ->"), None);
        // A name in a slot is never translated piece by piece: only a whole entry counts.
        assert_eq!(t("Warped -> Home (ON)").as_deref(), Some("Went to Home (ON)"));
        assert!(parse_template("{} {}").is_none(), "too general");
        assert!(parse_template("A {}{} B").is_none(), "slots must be apart");
        assert!(parse_template("Use {{braces}} {}").is_none());
    }

    #[test]
    fn names_and_built_texts_keep_data_whole() {
        let _lock = test_lock();
        let root = make_temp_stuff("names_fmt");
        std::fs::write(
            root.join("languages").join("xx-XX.json"),
            r#"{"code":"xx-XX","name":"Test","strings":{
                "Back":"go back",
                "Light":"calm",
                "Tattoo Zone: Back":"spine",
                "Remove Current Zone Tattoos ({zone_lbl})":"Wipe zone {zone_lbl}",
                "[{}] {} (0x{:08X}) -> {tgt_lbl}":"{tgt_lbl} plays [{}] {} (0x{:08X})"
            }}"#,
        )
        .unwrap();
        init_languages(&root, "en");
        let key = "[{}] {} (0x{:08X}) -> {tgt_lbl}";
        let vals = ["Dances", "Zombie Attack (Light)", "0000BEEF", "Player"];
        // English: the key filled in order, the same text as `format!`.
        assert_eq!(tr_fmt(key, &vals), "[Dances] Zombie Attack (Light) (0x0000BEEF) -> Player");
        assert_eq!(tr_name("Tattoo Zone", "Back").as_ref(), "Back");

        assert!(set_language("xx-XX"));
        // Values go in whole, named slots by name and unnamed ones in order.
        assert_eq!(tr_fmt(key, &vals), "Player plays [Dances] Zombie Attack (Light) (0x0000BEEF)");
        // No key: the key itself, filled.
        assert_eq!(tr_fmt("{} [{}]", &["Rose", "Back"]), "Rose [Back]");
        // A name uses only its context entry, never the menu word.
        assert_eq!(tr_name("Tattoo Zone", "Back").as_ref(), "spine");
        assert_eq!(tr_name("Tattoo Zone", "Light").as_ref(), "Light");
        assert_eq!(
            tr_fmt("Remove Current Zone Tattoos ({zone_lbl})", &[&tr_name("Tattoo Zone", "Back")]),
            "Wipe zone spine"
        );
        assert!(set_language("en"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ellipsis_stays_after_the_cut_word() {
        assert_eq!(with_ellipsis("Ambrosia Service Worker ("), "Ambrosia Service Worker...");
        assert_eq!(with_ellipsis("تبدیل شدن به: Bank Finale — Police Offi"), "تبدیل شدن به: Bank Finale — Police Offi\u{200E}...");
        assert_eq!(with_ellipsis("سرعت 25"), "سرعت 25...");
        assert_eq!(with_ellipsis("Item 0x1234"), "Item 0x1234...");
    }

    #[test]
    fn search_fold_ignores_marks_and_half_spaces() {
        assert_eq!(search_fold("\u{202B}می\u{200C}خوام\u{202C}\u{200F}"), "میخوام");
        assert_eq!(search_fold("كيف"), "کیف");
        assert_eq!(search_fold("God MODE"), "god mode");
        assert!(crate::config::is_key_name("Delete") && crate::config::is_key_name("F9"));
        assert!(crate::config::is_key_name("HOME") && crate::config::is_key_name("Home"));
        assert!(!crate::config::is_key_name("None") && !crate::config::is_key_name("Delete All"));
    }

    #[test]
    fn module_limit_stress_i18n_parser_and_ten_packs() {
        let _lock = test_lock();

        // 1. Adversarial JSON fuzzing: truncated, invalid escapes, lone surrogates, 1000x nesting,
        //    mixed value types, huge strings, and trailing commas -> 0 panics / 0 stack overflow!
        let deep_arr = format!(
            "{{\"code\":\"xx\",\"junk\":{}{},\"strings\":{{\"A\":\"B\"}}}}",
            "[".repeat(1000),
            "]".repeat(1000)
        );
        let deep_obj = format!(
            "{{\"code\":\"xx\",\"junk\":{}{},\"strings\":{{\"A\":\"B\"}}}}",
            "{\"a\":".repeat(1000),
            "}".repeat(1000)
        );
        let huge_str = format!(
            "{{\"code\":\"xx\",\"name\":\"Huge\",\"strings\":{{\"K\":\"{}\"}}}}",
            "Я".repeat(4096)
        );
        let malformed_cases = [
            "",
            "   ",
            "{",
            "}",
            "[]",
            "null",
            "{\"code\":",
            "{\"code\":\"x\",\"strings\":{\"k\":\"unterminated",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\q\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\u12\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uZZZZ\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uD800\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uDC00\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uD800\\u0041\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":\"\\uD83D\\uDE00\"}}",
            "{\"code\":\"x\",\"strings\":{\"k\":123,\"m\":true,\"n\":null,\"o\":[1,2],\"p\":{\"z\":9},\"ok\":\"yes\",}}",
            "\u{FEFF}{\"code\":\"bom\",\"name\":\"BOM Pack\",\"strings\":{\"Main Menu\":\"BOM Menu\",},}",
            deep_arr.as_str(),
            deep_obj.as_str(),
            huge_str.as_str(),
        ];
        for raw in malformed_cases {
            let _ = parse_language_pack(raw, "fallback");
        }
        assert!(parse_language_pack(&deep_arr, "xx").is_none(), "1000-deep JSON must hit depth cap safely");
        assert!(parse_language_pack(&deep_obj, "xx").is_none(), "1000-deep object must hit depth cap safely");
        let parsed_huge = parse_language_pack(&huge_str, "xx").expect("valid huge UTF-8 pack must parse");
        assert_eq!(parsed_huge.strings.get("K").map(|s| s.chars().count()), Some(4096));

        // 2. Live end-to-end load of ALL 10 repository language packs & dynamic phrase stress!
        let repo_lang_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config/languages");
        let root = make_temp_stuff("limit_stress_10packs");
        let dst_lang_dir = root.join("languages");
        let locales = [
            "en-US", "de-DE", "es-ES", "fa-IR", "fr-FR", "it-IT", "pt-BR", "ru-RU", "tr-TR",
            "zh-CN", "zh-TW",
        ];
        for loc in locales {
            std::fs::copy(
                repo_lang_dir.join(format!("{loc}.json")),
                dst_lang_dir.join(format!("{loc}.json")),
            )
            .expect("copy language pack");
        }
        init_languages(&root, "en");
        assert!(is_english());
        // Built-in English + 10 non-English packs (identity en-US template skipped for 0.00ms bypass).
        assert_eq!(available_languages().len(), 11);

        let dynamic_cases = [
            "--- Quick Actions ---",
            "Saved Outfits (42)",
            "Offline | Detecting...",
            "Add $5,000,000",
            "Remove $10,000",
            "Pin: God Mode",
            "Unpin: God Mode",
            "Lv. 5 / 5",
            "Preset #3",
            "Vehicle Extra #2",
            "Join by Address ([::1]:7788)...",
            "---Live Vehicle Mod Categories (42 Slots | 3 Applied)---",
            "Clipboard: K7M-9P2",
            "Host: 1:1 Shared World",
            "Teleport to Alex",
            "Kick Alex",
            "Ban (IP) Alex",
            "Copy Invite Code (K7M-9P2)",
            "Players & Teleport (3)",
            "---Nearby LAN / VPN Lobbies (2)---",
            "---Public Online Lobbies (4)---",
        ];
        for &loc in &locales[1..] {
            assert!(set_language(loc), "failed to activate {loc}");
            assert_eq!(active_language(), loc);
            assert_eq!(uses_turkish_casing(), loc == "tr-TR");
            for phrase in dynamic_cases {
                // Persian gamers say `Lv.` as it is, so fa-IR keeps that word in English.
                if loc == "fa-IR" && phrase.starts_with("Lv. ") {
                    continue;
                }
                let out = tr(phrase);
                assert!(
                    !out.trim().is_empty(),
                    "{loc}: dynamic phrase {phrase:?} produced empty output"
                );
                assert_ne!(
                    out.as_ref(),
                    phrase,
                    "{loc}: dynamic phrase {phrase:?} fell back untranslated"
                );
            }
            // Empty & weird keys must never panic.
            assert_eq!(tr("").as_ref(), "");
            let _ = tr("()");
            let _ = tr(" --- ");
            let _ = tr(" | | | ");
            let _ = tr(&"Ж".repeat(512));
        }

        assert!(set_language("en"));
        assert!(is_english());
        assert!(!uses_turkish_casing());
        let _ = std::fs::remove_dir_all(&root);
    }
}
