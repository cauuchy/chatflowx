use skia_safe::FontMgr;

use crate::config::DEFAULT_FONT_FAMILY;

pub fn list_system_fonts() -> Vec<String> {
    let mgr = FontMgr::new();
    let count = mgr.count_families();
    let mut fonts: Vec<String> = (0..count).map(|i| mgr.family_name(i)).collect();

    fonts.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    fonts.dedup();

    if !fonts
        .iter()
        .any(|name| name.eq_ignore_ascii_case(DEFAULT_FONT_FAMILY))
    {
        fonts.insert(0, DEFAULT_FONT_FAMILY.into());
    }

    fonts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_001_list_includes_default() {
        let fonts = list_system_fonts();
        assert!(!fonts.is_empty());
        assert!(
            fonts
                .iter()
                .any(|name| name.eq_ignore_ascii_case(DEFAULT_FONT_FAMILY))
        );
    }
}
