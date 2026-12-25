//! Codes of languages, such as `fr`, `pt-BR` or `zh-Hant`.

use crate::market::is_country;

/// ISO 639-1.
const CODES: &str = "\
    aa ab ae af ak am an ar as av ay az ba be bg bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de \
    dv dz ee el en eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia \
    id ie ig ii ik io is it iu ja jv ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo \
    lt lu lv mg mh mi mk ml mn mr ms mt my na nb nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl \
    ps pt qu rm rn ro ru rw sa sc sd se sg si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk \
    tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

/// The code in its usual form, so `PT-br` gives `pt-BR`. `None` if it is wrong.
///
/// After the language, there can be a script with four letters, and then a country or an area with
/// three digits, such as `419` for Latin America. A language with three letters is not looked up,
/// because there are thousands.
pub(crate) fn usual_code(text: &str) -> Option<String> {
    let letters = |part: &str| part.bytes().all(|b| b.is_ascii_alphabetic());
    let mut parts = text.split('-').peekable();
    let mut code = parts.next()?.to_ascii_lowercase();
    let is_known = match code.len() {
        2 => CODES.split_ascii_whitespace().any(|known| known == code),
        3 => letters(&code),
        _ => false,
    };
    if !is_known {
        return None;
    }
    if let Some(script) = parts.next_if(|part| part.len() == 4 && letters(part)) {
        let (first, rest) = script.split_at(1);
        code.push('-');
        code.push_str(&first.to_ascii_uppercase());
        code.push_str(&rest.to_ascii_lowercase());
    }
    if let Some(place) = parts.next() {
        let place = place.to_ascii_uppercase();
        let is_area = place.len() == 3 && place.bytes().all(|b| b.is_ascii_digit());
        if !is_area && !is_country(&place) {
            return None;
        }
        code.push('-');
        code.push_str(&place);
    }
    parts.next().is_none().then_some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_complete() {
        let list: Vec<_> = CODES.split_ascii_whitespace().collect();
        assert_eq!(list.len(), 183);
        assert!(list.is_sorted_by(|a, b| a < b));
    }

    #[test]
    fn codes_get_their_usual_form() {
        for (text, code) in [
            ("fr", "fr"),
            ("FR", "fr"),
            ("pt-br", "pt-BR"),
            ("ZH-hant-tw", "zh-Hant-TW"),
            ("sr-LATN", "sr-Latn"),
            ("es-419", "es-419"),
            ("gsw-CH", "gsw-CH"),
        ] {
            assert_eq!(usual_code(text).as_deref(), Some(code), "{text}");
        }
        for wrong in [
            "",
            "f",
            "jp",
            "cz",
            "french",
            "fr-",
            "-fr",
            "fr-XX",
            "fr-FR-FR",
            "fr-FR-Latn",
            "fr_FR",
            " fr",
            "f1",
            "f1r",
            "zh-Han",
            "zh-Ha1t",
            "es-41",
            "é",
            "éa",
            "fr-éa",
            "fr-ééé",
            "fr-éé",
        ] {
            assert_eq!(usual_code(wrong), None, "{wrong}");
        }
    }
}
