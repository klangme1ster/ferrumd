//! The color schemes.
//!
//! All but `LIGHT` and `DARK` follow well-known themes; THIRD-PARTY-NOTICES.md names their
//! licenses. Colors that were too faint on their background are darkened or lightened, and
//! translucent ones are mixed with the background.

use ferrumd_syntax::Alert;

/// A color scheme. Colors are `0x00RRGGBB`.
#[derive(Debug, PartialEq)]
pub struct Theme {
    /// Shown in the menu; also used on the command line and in the state file.
    pub name: &'static str,
    /// Belongs to the dark themes.
    pub dark: bool,
    pub background: u32,
    pub text: u32,
    /// Less important text and markers.
    pub muted: u32,
    pub link: u32,
    /// Background of code, bars and the sidebar.
    pub panel: u32,
    /// Background of highlighted text and search matches.
    pub mark: u32,
    /// Rules, borders and scrollbars.
    pub line: u32,
    pub selection: u32,
    /// Code in the source.
    pub code: u32,
    /// Words, strings and numbers in source code.
    pub keyword: u32,
    pub string: u32,
    pub number: u32,
    /// Bars of note, tip, important, warning and caution.
    pub alerts: [u32; 5],
}

/// Alert bars of GitHub, for themes without colors of their own.
const ALERTS: [u32; 5] = [
    0x0031_6dca,
    0x0034_7d39,
    0x0082_56d0,
    0x00ae_7c14,
    0x00c9_3c37,
];

/// The default light theme.
pub const LIGHT: Theme = Theme {
    name: "Light",
    dark: false,
    background: 0x00ff_ffff,
    text: 0x0030_3133,
    muted: 0x0080_8589,
    link: 0x0021_7a5b,
    panel: 0x00f3_f4f5,
    mark: 0x00ff_ec8b,
    line: 0x00d8_dbde,
    selection: 0x00b4_d5fe,
    code: 0x008a_4b08,
    keyword: 0x007a_3e9d,
    string: 0x008a_4b08,
    number: 0x001f_5fae,
    alerts: ALERTS,
};

/// The default dark theme.
pub const DARK: Theme = Theme {
    name: "Dark",
    dark: true,
    background: 0x001e_1f22,
    text: 0x00d4_d6d9,
    muted: 0x008b_9096,
    link: 0x006c_c9a7,
    panel: 0x002b_2d31,
    mark: 0x0066_5a1e,
    line: 0x0044_474c,
    selection: 0x0026_4f78,
    code: 0x00d7_a65f,
    keyword: 0x00c5_94d8,
    string: 0x00d7_a65f,
    number: 0x007f_b4e0,
    alerts: ALERTS,
};

/// One Dark by GitHub (Atom), as shipped with Zed.
pub const ONE_DARK: Theme = Theme {
    name: "One Dark",
    dark: true,
    background: 0x0028_2c33,
    text: 0x00c1_c5ce,
    muted: 0x00a9_afbc,
    link: 0x0074_ade8,
    panel: 0x002f_343e,
    mark: 0x005f_594b,
    line: 0x0046_4b57,
    selection: 0x003f_5369,
    code: 0x00a1_c181,
    keyword: 0x00c0_88da,
    string: 0x00a1_c181,
    number: 0x00bf_956a,
    alerts: [
        0x0074_ade8,
        0x00a1_c181,
        0x00b4_77cf,
        0x00de_c184,
        0x00d0_7277,
    ],
};

/// One Light by GitHub (Atom), as shipped with Zed.
pub const ONE_LIGHT: Theme = Theme {
    name: "One Light",
    dark: false,
    background: 0x00fa_fafa,
    text: 0x0024_2529,
    muted: 0x0058_585a,
    link: 0x0054_6dce,
    panel: 0x00eb_ebec,
    mark: 0x00e0_d8b6,
    line: 0x00c9_c9ca,
    selection: 0x00cb_d3f3,
    code: 0x0050_7f46,
    keyword: 0x00a4_49ab,
    string: 0x0048_743f,
    number: 0x0096_6a14,
    alerts: [
        0x005c_78e2,
        0x0066_9f59,
        0x00a4_49ab,
        0x00a4_8819,
        0x00d3_6151,
    ],
};

/// Ayu Dark by Ike Ku, as shipped with Zed.
pub const AYU_DARK: Theme = Theme {
    name: "Ayu Dark",
    dark: true,
    background: 0x000d_1016,
    text: 0x00bf_bdb6,
    muted: 0x008a_8986,
    link: 0x005a_c1fe,
    panel: 0x001f_2127,
    mark: 0x0055_4129,
    line: 0x003f_4043,
    selection: 0x0024_455c,
    code: 0x00a9_d94b,
    keyword: 0x00ff_8f40,
    string: 0x00a9_d94b,
    number: 0x00d2_a6ff,
    alerts: [
        0x005a_c1fe,
        0x00aa_d84c,
        0x00d2_a6ff,
        0x00fe_b454,
        0x00ef_7177,
    ],
};

/// Ayu Light by Ike Ku, as shipped with Zed.
pub const AYU_LIGHT: Theme = Theme {
    name: "Ayu Light",
    dark: false,
    background: 0x00fc_fcfc,
    text: 0x005c_6166,
    muted: 0x0085_888c,
    link: 0x002d_7ab0,
    panel: 0x00ec_eced,
    mark: 0x00f9_e4c6,
    line: 0x00cf_d1d2,
    selection: 0x00c2_e0f5,
    code: 0x005f_7f00,
    keyword: 0x00b3_5a00,
    string: 0x0055_7200,
    number: 0x008a_5cb8,
    alerts: [
        0x0039_99de,
        0x0076_9f04,
        0x00a3_7acc,
        0x00bc_8739,
        0x00e5_6d6c,
    ],
};

/// Ayu Mirage by Ike Ku, as shipped with Zed.
pub const AYU_MIRAGE: Theme = Theme {
    name: "Ayu Mirage",
    dark: true,
    background: 0x0024_2835,
    text: 0x00cc_cac2,
    muted: 0x009a_9a98,
    link: 0x0072_cffe,
    panel: 0x0035_3944,
    mark: 0x0065_5a47,
    line: 0x0053_565d,
    selection: 0x003b_5a71,
    code: 0x00d4_fe7f,
    keyword: 0x00ff_ad66,
    string: 0x00d4_fe7f,
    number: 0x00df_bfff,
    alerts: [
        0x0072_cffe,
        0x00d5_fe80,
        0x00df_bfff,
        0x00fe_cf72,
        0x00f1_8779,
    ],
};

/// Solarized Light by Ethan Schoonover, as shipped with VS Code.
pub const SOLARIZED_LIGHT: Theme = Theme {
    name: "Solarized Light",
    dark: false,
    background: 0x00fd_f6e3,
    text: 0x0055_686f,
    muted: 0x007b_8787,
    link: 0x0020_76b2,
    panel: 0x00ee_e8d5,
    mark: 0x00e7_d59f,
    line: 0x00dd_d6c1,
    selection: 0x00c9_dcdf,
    code: 0x0021_7e77,
    keyword: 0x0065_7600,
    string: 0x001d_7770,
    number: 0x00c0_2f7a,
    alerts: [
        0x0026_8bd2,
        0x0084_9700,
        0x006c_71c4,
        0x00b3_8800,
        0x00dc_322f,
    ],
};

/// Solarized Dark by Ethan Schoonover, as shipped with VS Code.
pub const SOLARIZED_DARK: Theme = Theme {
    name: "Solarized Dark",
    dark: true,
    background: 0x0000_2b36,
    text: 0x0099_a6a8,
    muted: 0x006a_7e84,
    link: 0x0037_94d6,
    panel: 0x0007_3642,
    mark: 0x0036_4726,
    line: 0x002c_4c56,
    selection: 0x0027_4642,
    code: 0x002a_a198,
    keyword: 0x0085_9900,
    string: 0x002a_a198,
    number: 0x00ea_72aa,
    alerts: [
        0x0026_8bd2,
        0x0085_9900,
        0x006c_71c4,
        0x00b5_8900,
        0x00dc_322f,
    ],
};

/// The default light theme of VS Code.
pub const LIGHT_MODERN: Theme = Theme {
    name: "Light Modern",
    dark: false,
    background: 0x00ff_ffff,
    text: 0x003b_3b3b,
    muted: 0x0061_6161,
    link: 0x0000_5fb8,
    panel: 0x00f8_f8f8,
    mark: 0x00ff_ec8b,
    line: 0x00e5_e5e5,
    selection: 0x00ad_d6ff,
    code: 0x0080_0000,
    keyword: 0x0000_00ff,
    string: 0x00a3_1515,
    number: 0x0009_8658,
    alerts: ALERTS,
};

/// The default dark theme of VS Code.
pub const DARK_MODERN: Theme = Theme {
    name: "Dark Modern",
    dark: true,
    background: 0x001f_1f1f,
    text: 0x00cc_cccc,
    muted: 0x009d_9d9d,
    link: 0x004d_aafc,
    panel: 0x002b_2b2b,
    mark: 0x006b_4c0e,
    line: 0x0045_4545,
    selection: 0x0026_4f78,
    code: 0x00ce_9178,
    keyword: 0x0056_9cd6,
    string: 0x00ce_9178,
    number: 0x00b5_cea8,
    alerts: ALERTS,
};

/// All themes in the order of the menu.
pub const THEMES: [&Theme; 11] = [
    &LIGHT,
    &AYU_LIGHT,
    &LIGHT_MODERN,
    &ONE_LIGHT,
    &SOLARIZED_LIGHT,
    &DARK,
    &AYU_DARK,
    &AYU_MIRAGE,
    &DARK_MODERN,
    &ONE_DARK,
    &SOLARIZED_DARK,
];

impl Theme {
    /// The theme with this name; upper and lower case are the same.
    pub fn find(name: &str) -> Option<&'static Theme> {
        THEMES
            .into_iter()
            .find(|theme| theme.name.eq_ignore_ascii_case(name))
    }

    /// The color of an alert's bar.
    pub fn alert(&self, alert: Alert) -> u32 {
        let [note, tip, important, warning, caution] = self.alerts;
        match alert {
            Alert::Note => note,
            Alert::Tip => tip,
            Alert::Important => important,
            Alert::Warning => warning,
            Alert::Caution => caution,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contrast of two colors from 1 to 21, as defined by WCAG 2.
    fn contrast(a: u32, b: u32) -> f64 {
        let luminance = |color: u32| {
            let part = |shift: u32| {
                let value = f64::from(color >> shift & 0xff) / 255.0;
                if value <= 0.03928 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_theme_is_readable() {
        for t in THEMES {
            let mut pairs = vec![
                ("text", t.text, t.background, 4.5),
                ("text on panel", t.text, t.panel, 4.5),
                ("text on mark", t.text, t.mark, 4.0),
                ("text on selection", t.text, t.selection, 4.0),
                ("link", t.link, t.background, 4.5),
                ("code", t.code, t.background, 4.5),
                ("keyword", t.keyword, t.background, 4.5),
                ("string", t.string, t.background, 4.5),
                ("number", t.number, t.background, 4.5),
                ("keyword on panel", t.keyword, t.panel, 4.0),
                ("string on panel", t.string, t.panel, 4.0),
                ("number on panel", t.number, t.panel, 4.0),
                ("muted", t.muted, t.background, 3.0),
                ("muted on panel", t.muted, t.panel, 3.0),
                ("panel", t.panel, t.background, 1.05),
                ("selection", t.selection, t.background, 1.25),
                ("selection on panel", t.selection, t.panel, 1.15),
                ("line on panel", t.line, t.panel, 1.15),
            ];
            pairs.extend(t.alerts.map(|bar| ("alert", bar, t.background, 2.8)));
            for (what, a, b, least) in pairs {
                let found = contrast(a, b);
                assert!(found >= least, "{}: {what} has only {found:.2}", t.name);
            }
            assert_eq!(t.dark, contrast(t.background, 0) < contrast(t.text, 0));
        }
    }

    #[test]
    fn themes_are_found_by_their_unique_names() {
        for theme in THEMES {
            assert_eq!(Theme::find(&theme.name.to_uppercase()), Some(theme));
        }
        assert_eq!(Theme::find("nonsense"), None);
    }
}
