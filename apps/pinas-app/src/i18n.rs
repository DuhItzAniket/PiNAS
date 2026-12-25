//! International localization (10 languages) with automatic OS locale detection
//! and RTL support for Arabic.
//!
//! Persisted in `localStorage` under `pinas-lang` and applied to
//! `<html lang="..." dir="ltr|rtl">`.

use leptos::prelude::*;

const KEY: &str = "pinas-lang";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Es,
    Fr,
    De,
    Pt,
    Hi,
    Zh,
    Ja,
    Ko,
    Ar,
}

impl Lang {
    pub const ALL: &'static [Lang] =
        &[Lang::En, Lang::Es, Lang::Fr, Lang::De, Lang::Pt, Lang::Hi, Lang::Zh, Lang::Ja, Lang::Ko, Lang::Ar];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::Pt => "pt",
            Lang::Hi => "hi",
            Lang::Zh => "zh",
            Lang::Ja => "ja",
            Lang::Ko => "ko",
            Lang::Ar => "ar",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::De => "Deutsch",
            Lang::Pt => "Português",
            Lang::Hi => "हिन्दी",
            Lang::Zh => "中文",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
            Lang::Ar => "العربية",
        }
    }

    pub fn is_rtl(self) -> bool {
        matches!(self, Lang::Ar)
    }

    /// Parse a BCP-47 language tag (e.g. `"es-MX"`, `"zh-Hans-CN"`, `"ar-SA"`).
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.trim().split(['-', '_']).next()?.to_ascii_lowercase();
        match primary.as_str() {
            "en" => Some(Lang::En),
            "es" => Some(Lang::Es),
            "fr" => Some(Lang::Fr),
            "de" => Some(Lang::De),
            "pt" => Some(Lang::Pt),
            "hi" => Some(Lang::Hi),
            "zh" => Some(Lang::Zh),
            "ja" => Some(Lang::Ja),
            "ko" => Some(Lang::Ko),
            "ar" => Some(Lang::Ar),
            _ => None,
        }
    }
}

/// All translation keys verified by the completeness test.
#[cfg(test)]
pub const ALL_KEYS: &[&str] = &[
    "nav.devices",
    "nav.flash",
    "nav.catalog",
    "nav.agents",
    "nav.recipes",
    "nav.boards",
    "nav.help",
    "theme.light",
    "theme.dark",
    "sound.on",
    "sound.off",
    "help.sound",
    "action.add_pi",
    "action.pair",
    "action.close",
    "action.open",
    "action.connect",
    "action.disconnect",
    "action.import",
    "action.back",
    "action.next",
    "action.scan",
    "action.onboard",
    "devices.empty",
    "devices.import_title",
    "flash.desktop_only",
    "recipes.any_board",
    "compat.ok",
    "compat.check",
    "compat.no",
    "tag.reboot",
    "tag.rollback",
    "tag.verified",
    "help.this_screen",
    "help.guides",
    "help.language",
    "guide.connect",
    "guide.agents",
    "guide.recipes",
    "guide.storage",
    "guide.about",
];

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn initial() -> Lang {
    if let Some(saved) = storage().and_then(|s| s.get_item(KEY).ok().flatten())
        && let Some(lang) = Lang::from_tag(&saved)
    {
        return lang;
    }
    if let Some(nav_tag) = web_sys::window().and_then(|w| w.navigator().language())
        && let Some(lang) = Lang::from_tag(&nav_tag)
    {
        return lang;
    }
    Lang::En
}

pub fn apply(lang: Lang) {
    if let Some(el) = document().document_element() {
        let _ = el.set_attribute("lang", lang.code());
        let _ = el.set_attribute("dir", if lang.is_rtl() { "rtl" } else { "ltr" });
    }
    if let Some(s) = storage() {
        let _ = s.set_item(KEY, lang.code());
    }
}

pub fn tr(lang: Lang, key: &'static str) -> &'static str {
    match lang {
        Lang::En => tr_en(key),
        Lang::Es => tr_es(key),
        Lang::Fr => tr_fr(key),
        Lang::De => tr_de(key),
        Lang::Pt => tr_pt(key),
        Lang::Hi => tr_hi(key),
        Lang::Zh => tr_zh(key),
        Lang::Ja => tr_ja(key),
        Lang::Ko => tr_ko(key),
        Lang::Ar => tr_ar(key),
    }
}

fn tr_en(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "Devices",
        "nav.flash" => "Flash",
        "nav.catalog" => "Catalog",
        "nav.agents" => "Agents",
        "nav.recipes" => "Recipes",
        "nav.boards" => "Boards",
        "nav.help" => "Help",
        "theme.light" => "Light",
        "theme.dark" => "Dark",
        "sound.on" => "Sound on",
        "sound.off" => "Muted",
        "help.sound" => "Sound",
        "action.add_pi" => "Add Pi",
        "action.pair" => "Pair",
        "action.close" => "Close",
        "action.open" => "Open",
        "action.connect" => "Connect",
        "action.disconnect" => "Disconnect",
        "action.import" => "Import",
        "action.back" => "Back",
        "action.next" => "Next",
        "action.scan" => "Scan",
        "action.onboard" => "Onboard",
        "devices.empty" => "No devices",
        "devices.import_title" => "Import paired device",
        "flash.desktop_only" => "Desktop only",
        "recipes.any_board" => "Any board",
        "compat.ok" => "Compatible",
        "compat.check" => "Check device",
        "compat.no" => "Unsupported",
        "tag.reboot" => "Reboot",
        "tag.rollback" => "Rollback",
        "tag.verified" => "Verified",
        "help.this_screen" => "This screen",
        "help.guides" => "Guides",
        "help.language" => "Language",
        "guide.connect" => "Connecting (USB / Wi-Fi / Hotspot)",
        "guide.agents" => "AI Agents",
        "guide.recipes" => "Recipes & Safety",
        "guide.storage" => "NAS & Storage",
        "guide.about" => "About PiNAS",
        other => other,
    }
}

fn tr_es(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "Dispositivos",
        "nav.flash" => "Grabar",
        "nav.catalog" => "Catálogo",
        "nav.agents" => "Agentes",
        "nav.recipes" => "Recetas",
        "nav.boards" => "Placas",
        "nav.help" => "Ayuda",
        "theme.light" => "Claro",
        "theme.dark" => "Oscuro",
        "sound.on" => "Sonido",
        "sound.off" => "Silencio",
        "help.sound" => "Sonido",
        "action.add_pi" => "Añadir Pi",
        "action.pair" => "Vincular",
        "action.close" => "Cerrar",
        "action.open" => "Abrir",
        "action.connect" => "Conectar",
        "action.disconnect" => "Desconectar",
        "action.import" => "Importar",
        "action.back" => "Atrás",
        "action.next" => "Siguiente",
        "action.scan" => "Buscar",
        "action.onboard" => "Configurar",
        "devices.empty" => "Sin dispositivos",
        "devices.import_title" => "Importar dispositivo vinculado",
        "flash.desktop_only" => "Solo escritorio",
        "recipes.any_board" => "Cualquier placa",
        "compat.ok" => "Compatible",
        "compat.check" => "Revisar",
        "compat.no" => "No compatible",
        "tag.reboot" => "Reinicio",
        "tag.rollback" => "Reversión",
        "tag.verified" => "Verificada",
        "help.this_screen" => "Esta pantalla",
        "help.guides" => "Guías",
        "help.language" => "Idioma",
        "guide.connect" => "Conexión (USB / Wi-Fi / Punto de acceso)",
        "guide.agents" => "Agentes de IA",
        "guide.recipes" => "Recetas y seguridad",
        "guide.storage" => "NAS y almacenamiento",
        "guide.about" => "Acerca de PiNAS",
        other => tr_en(other),
    }
}

fn tr_fr(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "Appareils",
        "nav.flash" => "Flasher",
        "nav.catalog" => "Catalogue",
        "nav.agents" => "Agents",
        "nav.recipes" => "Recettes",
        "nav.boards" => "Cartes",
        "nav.help" => "Aide",
        "theme.light" => "Clair",
        "theme.dark" => "Sombre",
        "sound.on" => "Son activé",
        "sound.off" => "Muet",
        "help.sound" => "Son",
        "action.add_pi" => "Ajouter Pi",
        "action.pair" => "Associer",
        "action.close" => "Fermer",
        "action.open" => "Ouvrir",
        "action.connect" => "Connecter",
        "action.disconnect" => "Déconnecter",
        "action.import" => "Importer",
        "action.back" => "Retour",
        "action.next" => "Suivant",
        "action.scan" => "Scanner",
        "action.onboard" => "Configurer",
        "devices.empty" => "Aucun appareil",
        "devices.import_title" => "Importer un appareil associé",
        "flash.desktop_only" => "Bureau uniquement",
        "recipes.any_board" => "Toute carte",
        "compat.ok" => "Compatible",
        "compat.check" => "Vérifier",
        "compat.no" => "Non pris en charge",
        "tag.reboot" => "Redémarrage",
        "tag.rollback" => "Restauration",
        "tag.verified" => "Vérifiée",
        "help.this_screen" => "Cet écran",
        "help.guides" => "Guides",
        "help.language" => "Langue",
        "guide.connect" => "Connexion (USB / Wi-Fi / Hotspot)",
        "guide.agents" => "Agents IA",
        "guide.recipes" => "Recettes et sécurité",
        "guide.storage" => "NAS et stockage",
        "guide.about" => "À propos de PiNAS",
        other => tr_en(other),
    }
}

fn tr_de(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "Geräte",
        "nav.flash" => "Flashen",
        "nav.catalog" => "Katalog",
        "nav.agents" => "Agenten",
        "nav.recipes" => "Rezepte",
        "nav.boards" => "Boards",
        "nav.help" => "Hilfe",
        "theme.light" => "Hell",
        "theme.dark" => "Dunkel",
        "sound.on" => "Ton an",
        "sound.off" => "Stumm",
        "help.sound" => "Ton",
        "action.add_pi" => "Pi hinzufügen",
        "action.pair" => "Koppeln",
        "action.close" => "Schließen",
        "action.open" => "Öffnen",
        "action.connect" => "Verbinden",
        "action.disconnect" => "Trennen",
        "action.import" => "Importieren",
        "action.back" => "Zurück",
        "action.next" => "Weiter",
        "action.scan" => "Scannen",
        "action.onboard" => "Einrichten",
        "devices.empty" => "Keine Geräte",
        "devices.import_title" => "Gekoppeltes Gerät importieren",
        "flash.desktop_only" => "Nur Desktop",
        "recipes.any_board" => "Jedes Board",
        "compat.ok" => "Kompatibel",
        "compat.check" => "Prüfen",
        "compat.no" => "Nicht unterstützt",
        "tag.reboot" => "Neustart",
        "tag.rollback" => "Rollback",
        "tag.verified" => "Verifiziert",
        "help.this_screen" => "Dieser Bildschirm",
        "help.guides" => "Anleitungen",
        "help.language" => "Sprache",
        "guide.connect" => "Verbindung (USB / WLAN / Hotspot)",
        "guide.agents" => "KI-Agenten",
        "guide.recipes" => "Rezepte & Sicherheit",
        "guide.storage" => "NAS & Speicher",
        "guide.about" => "Über PiNAS",
        other => tr_en(other),
    }
}

fn tr_pt(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "Dispositivos",
        "nav.flash" => "Gravar",
        "nav.catalog" => "Catálogo",
        "nav.agents" => "Agentes",
        "nav.recipes" => "Receitas",
        "nav.boards" => "Placas",
        "nav.help" => "Ajuda",
        "theme.light" => "Claro",
        "theme.dark" => "Escuro",
        "sound.on" => "Som ligado",
        "sound.off" => "Mudo",
        "help.sound" => "Som",
        "action.add_pi" => "Adicionar Pi",
        "action.pair" => "Parear",
        "action.close" => "Fechar",
        "action.open" => "Abrir",
        "action.connect" => "Conectar",
        "action.disconnect" => "Desconectar",
        "action.import" => "Importar",
        "action.back" => "Voltar",
        "action.next" => "Próximo",
        "action.scan" => "Procurar",
        "action.onboard" => "Configurar",
        "devices.empty" => "Sem dispositivos",
        "devices.import_title" => "Importar dispositivo pareado",
        "flash.desktop_only" => "Apenas desktop",
        "recipes.any_board" => "Qualquer placa",
        "compat.ok" => "Compatível",
        "compat.check" => "Verificar",
        "compat.no" => "Não suportado",
        "tag.reboot" => "Reinício",
        "tag.rollback" => "Reversão",
        "tag.verified" => "Verificada",
        "help.this_screen" => "Esta tela",
        "help.guides" => "Guias",
        "help.language" => "Idioma",
        "guide.connect" => "Conexão (USB / Wi-Fi / Hotspot)",
        "guide.agents" => "Agentes de IA",
        "guide.recipes" => "Receitas e segurança",
        "guide.storage" => "NAS e armazenamento",
        "guide.about" => "Sobre o PiNAS",
        other => tr_en(other),
    }
}

fn tr_hi(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "डिवाइस",
        "nav.flash" => "फ़्लैश",
        "nav.catalog" => "कैटलॉग",
        "nav.agents" => "एजेंट",
        "nav.recipes" => "रेसिपी",
        "nav.boards" => "बोर्ड",
        "nav.help" => "सहायता",
        "theme.light" => "लाइट",
        "theme.dark" => "डार्क",
        "sound.on" => "ध्वनि चालू",
        "sound.off" => "म्यूट",
        "help.sound" => "ध्वनि",
        "action.add_pi" => "Pi जोड़ें",
        "action.pair" => "पेयर करें",
        "action.close" => "बंद करें",
        "action.open" => "खोलें",
        "action.connect" => "कनेक्ट करें",
        "action.disconnect" => "डिस्कनेक्ट",
        "action.import" => "आयात करें",
        "action.back" => "पीछे",
        "action.next" => "आगे",
        "action.scan" => "स्कैन करें",
        "action.onboard" => "सेटअप करें",
        "devices.empty" => "कोई डिवाइस नहीं",
        "devices.import_title" => "पेयर्ड डिवाइस आयात करें",
        "flash.desktop_only" => "केवल डेस्कटॉप",
        "recipes.any_board" => "कोई भी बोर्ड",
        "compat.ok" => "अनुकूल",
        "compat.check" => "जाँचें",
        "compat.no" => "समर्थित नहीं",
        "tag.reboot" => "रीबूट",
        "tag.rollback" => "रोलबैक",
        "tag.verified" => "सत्यापित",
        "help.this_screen" => "यह स्क्रीन",
        "help.guides" => "गाइड",
        "help.language" => "भाषा",
        "guide.connect" => "कनेक्शन (USB / Wi-Fi / हॉटस्पॉट)",
        "guide.agents" => "AI एजेंट",
        "guide.recipes" => "रेसिपी और सुरक्षा",
        "guide.storage" => "NAS और स्टोरेज",
        "guide.about" => "PiNAS के बारे में",
        other => tr_en(other),
    }
}

fn tr_zh(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "设备",
        "nav.flash" => "烧录",
        "nav.catalog" => "目录",
        "nav.agents" => "智能体",
        "nav.recipes" => "配方",
        "nav.boards" => "主板",
        "nav.help" => "帮助",
        "theme.light" => "浅色",
        "theme.dark" => "深色",
        "sound.on" => "声音开启",
        "sound.off" => "已静音",
        "help.sound" => "声音",
        "action.add_pi" => "添加 Pi",
        "action.pair" => "配对",
        "action.close" => "关闭",
        "action.open" => "打开",
        "action.connect" => "连接",
        "action.disconnect" => "断开",
        "action.import" => "导入",
        "action.back" => "返回",
        "action.next" => "下一步",
        "action.scan" => "扫描",
        "action.onboard" => "引导",
        "devices.empty" => "暂无设备",
        "devices.import_title" => "导入已配对设备",
        "flash.desktop_only" => "仅限桌面端",
        "recipes.any_board" => "任意主板",
        "compat.ok" => "兼容",
        "compat.check" => "待确认",
        "compat.no" => "不支持",
        "tag.reboot" => "需重启",
        "tag.rollback" => "可回滚",
        "tag.verified" => "已验证",
        "help.this_screen" => "当前页面",
        "help.guides" => "指南",
        "help.language" => "语言",
        "guide.connect" => "连接方式 (USB / Wi-Fi / 热点)",
        "guide.agents" => "AI 智能体",
        "guide.recipes" => "配方与安全",
        "guide.storage" => "NAS 与存储",
        "guide.about" => "关于 PiNAS",
        other => tr_en(other),
    }
}

fn tr_ja(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "デバイス",
        "nav.flash" => "書込み",
        "nav.catalog" => "カタログ",
        "nav.agents" => "エージェント",
        "nav.recipes" => "レシピ",
        "nav.boards" => "ボード",
        "nav.help" => "ヘルプ",
        "theme.light" => "ライト",
        "theme.dark" => "ダーク",
        "sound.on" => "サウンドオン",
        "sound.off" => "ミュート",
        "help.sound" => "サウンド",
        "action.add_pi" => "Pi を追加",
        "action.pair" => "ペアリング",
        "action.close" => "閉じる",
        "action.open" => "開く",
        "action.connect" => "接続",
        "action.disconnect" => "切断",
        "action.import" => "インポート",
        "action.back" => "戻る",
        "action.next" => "次へ",
        "action.scan" => "スキャン",
        "action.onboard" => "セットアップ",
        "devices.empty" => "デバイスなし",
        "devices.import_title" => "ペア済みデバイスをインポート",
        "flash.desktop_only" => "デスクトップ専用",
        "recipes.any_board" => "すべてのボード",
        "compat.ok" => "対応",
        "compat.check" => "要確認",
        "compat.no" => "非対応",
        "tag.reboot" => "再起動",
        "tag.rollback" => "ロールバック",
        "tag.verified" => "検証済",
        "help.this_screen" => "この画面",
        "help.guides" => "ガイド",
        "help.language" => "言語",
        "guide.connect" => "接続 (USB / Wi-Fi / ホットスポット)",
        "guide.agents" => "AI エージェント",
        "guide.recipes" => "レシピと安全性",
        "guide.storage" => "NAS とストレージ",
        "guide.about" => "PiNAS について",
        other => tr_en(other),
    }
}

fn tr_ko(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "기기",
        "nav.flash" => "플래시",
        "nav.catalog" => "카탈로그",
        "nav.agents" => "에이전트",
        "nav.recipes" => "레시피",
        "nav.boards" => "보드",
        "nav.help" => "도움말",
        "theme.light" => "라이트",
        "theme.dark" => "다크",
        "sound.on" => "소리 켜짐",
        "sound.off" => "음소거",
        "help.sound" => "소리",
        "action.add_pi" => "Pi 추가",
        "action.pair" => "페어링",
        "action.close" => "닫기",
        "action.open" => "열기",
        "action.connect" => "연결",
        "action.disconnect" => "연결 해제",
        "action.import" => "가져오기",
        "action.back" => "이전",
        "action.next" => "다음",
        "action.scan" => "검색",
        "action.onboard" => "설정",
        "devices.empty" => "등록된 기기 없음",
        "devices.import_title" => "페어링된 기기 가져오기",
        "flash.desktop_only" => "데스크톱 전용",
        "recipes.any_board" => "모든 보드",
        "compat.ok" => "호환됨",
        "compat.check" => "확인 필요",
        "compat.no" => "미지원",
        "tag.reboot" => "재부팅",
        "tag.rollback" => "롤백",
        "tag.verified" => "검증됨",
        "help.this_screen" => "이 화면",
        "help.guides" => "가이드",
        "help.language" => "언어",
        "guide.connect" => "연결 (USB / Wi-Fi / 핫스팟)",
        "guide.agents" => "AI 에이전트",
        "guide.recipes" => "레시피 및 안전",
        "guide.storage" => "NAS 및 저장소",
        "guide.about" => "PiNAS 정보",
        other => tr_en(other),
    }
}

fn tr_ar(key: &'static str) -> &'static str {
    match key {
        "nav.devices" => "الأجهزة",
        "nav.flash" => "نسخ النظام",
        "nav.catalog" => "الدليل",
        "nav.agents" => "الوكلاء",
        "nav.recipes" => "الوصفات",
        "nav.boards" => "اللوحات",
        "nav.help" => "مساعدة",
        "theme.light" => "فاتح",
        "theme.dark" => "داكن",
        "sound.on" => "الصوت مفعل",
        "sound.off" => "مكتوم",
        "help.sound" => "الصوت",
        "action.add_pi" => "إضافة Pi",
        "action.pair" => "إقران",
        "action.close" => "إغلاق",
        "action.open" => "فتح",
        "action.connect" => "اتصال",
        "action.disconnect" => "قطع الاتصال",
        "action.import" => "استيراد",
        "action.back" => "رجوع",
        "action.next" => "التالي",
        "action.scan" => "فحص",
        "action.onboard" => "إعداد",
        "devices.empty" => "لا توجد أجهزة",
        "devices.import_title" => "استيراد جهاز مقترن",
        "flash.desktop_only" => "سطح المكتب فقط",
        "recipes.any_board" => "أي لوحة",
        "compat.ok" => "متوافق",
        "compat.check" => "تحقق",
        "compat.no" => "غير مدعوم",
        "tag.reboot" => "إعادة تشغيل",
        "tag.rollback" => "تراجع",
        "tag.verified" => "موثقة",
        "help.this_screen" => "هذه الشاشة",
        "help.guides" => "الأدلة",
        "help.language" => "اللغة",
        "guide.connect" => "الاتصال (USB / Wi-Fi / نقطة اتصال)",
        "guide.agents" => "وكلاء الذكاء الاصطناعي",
        "guide.recipes" => "الوصفات والأمان",
        "guide.storage" => "NAS والتخزين",
        "guide.about" => "حول PiNAS",
        other => tr_en(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_tag_parses_bcp47_locales() {
        assert_eq!(Lang::from_tag("en-US"), Some(Lang::En));
        assert_eq!(Lang::from_tag("es-MX"), Some(Lang::Es));
        assert_eq!(Lang::from_tag("fr-FR"), Some(Lang::Fr));
        assert_eq!(Lang::from_tag("de_DE"), Some(Lang::De));
        assert_eq!(Lang::from_tag("pt-BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_tag("hi-IN"), Some(Lang::Hi));
        assert_eq!(Lang::from_tag("zh-Hans-CN"), Some(Lang::Zh));
        assert_eq!(Lang::from_tag("ja"), Some(Lang::Ja));
        assert_eq!(Lang::from_tag("ko-KR"), Some(Lang::Ko));
        assert_eq!(Lang::from_tag("ar-SA"), Some(Lang::Ar));
        assert_eq!(Lang::from_tag("xx-ZZ"), None);
        assert!(Lang::Ar.is_rtl());
        assert!(!Lang::En.is_rtl());
    }

    #[test]
    fn all_locales_have_complete_translations() {
        for &lang in Lang::ALL {
            for &key in ALL_KEYS {
                let val = tr(lang, key);
                assert_ne!(val, key, "missing translation for ({lang:?}, {key})");
                assert!(!val.trim().is_empty(), "empty translation for ({lang:?}, {key})");
            }
        }
    }
}
