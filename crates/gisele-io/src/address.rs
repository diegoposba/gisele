//! Adresse d'images en ligne : une par carré de la carte, d'après son zoom et sa place.
//!
//! Une clé d'accès se trouve souvent dans l'adresse. Elle en est retirée avant d'être écrite où que
//! ce soit : il reste [`KEY`] à sa place.

use gisele_core::tile::TileId;

/// Ce qui tient la place d'une clé dans une adresse.
pub const KEY: &str = "{key}";

/// Noms que les services donnent à leur clé, sans majuscules ni tirets.
const NAMES: [&str; 12] = [
    "key",
    "apikey",
    "accesskey",
    "authkey",
    "subscriptionkey",
    "token",
    "accesstoken",
    "authtoken",
    "sessiontoken",
    "session",
    "signature",
    "password",
];
/// Serveurs qui se partagent le travail, quand l'adresse dit `{s}`.
const SERVERS: [&str; 3] = ["a", "b", "c"];

fn names_a_key(name: &str) -> bool {
    let name: String = name.chars().filter(|c| !matches!(c, '-' | '_')).collect();
    NAMES.contains(&name.to_ascii_lowercase().as_str())
}

/// Vrai pour un texte qui a la forme d'une clé, où qu'il soit dans l'adresse : celles de Google et de
/// Mapbox, les jetons signés, et les longues suites de chiffres et de lettres.
fn looks_like_a_key(text: &str) -> bool {
    let known = ["AIza", "pk.eyJ", "sk.eyJ", "eyJ"];
    let digits = text.bytes().filter(u8::is_ascii_digit).count();
    let whole = text.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let long = text.len() >= 32 && whole && (4..text.len() - 1).contains(&digits);
    long || text.len() >= 20 && known.iter().any(|start| text.starts_with(start))
}

/// Retire les clés d'une adresse. Donne aussi, dans l'ordre, chacune de celles qui y étaient.
/// `None` : elle en avait déjà été retirée.
pub fn split(address: &str) -> (String, Vec<Option<String>>) {
    let mut address = address.trim().to_owned();
    // Certaines adresses copiées ont leurs accolades écrites autrement.
    for (code, sign) in [("%7B", "{"), ("%7b", "{"), ("%7D", "}"), ("%7d", "}")] {
        address = address.replace(code, sign);
    }
    let mut keys = Vec::new();
    let mut hide = |text: &str, secret: bool| {
        let hidden = text.matches(KEY).count();
        if hidden == 0 && secret {
            keys.push(Some(text.to_owned()));
            return KEY.to_owned();
        }
        keys.extend(vec![None; hidden]);
        text.to_owned()
    };
    let (path, query) = match address.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (&*address, None),
    };
    let (scheme, path) = match path.split_once("://") {
        Some((scheme, path)) => (format!("{scheme}://"), path),
        None => (String::new(), path),
    };
    let steps = path.split('/').enumerate().map(|(rank, step)| {
        // « nom:motdepasse@serveur ».
        match step.rsplit_once('@').filter(|_| rank == 0) {
            Some((login, host)) => format!("{}@{host}", hide(login, true)),
            None => hide(step, looks_like_a_key(step)),
        }
    });
    let path = scheme + &steps.collect::<Vec<_>>().join("/");
    let Some(query) = query else {
        return (path, keys);
    };
    let pairs = query.split('&').map(|pair| match pair.split_once('=') {
        Some((name, value)) => {
            // Un numéro de carré n'est pas une clé, même s'il en porte le nom.
            let named = names_a_key(name) && !value.is_empty() && !value.starts_with('{');
            format!("{name}={}", hide(value, named || looks_like_a_key(value)))
        }
        None => hide(pair, false),
    });
    let query = pairs.collect::<Vec<_>>().join("&");
    (format!("{path}?{query}"), keys)
}

/// Remet les clés à leur place. `None` : il en manque.
pub fn join(address: &str, keys: &[String]) -> Option<String> {
    let mut parts = address.split(KEY);
    let mut whole = parts.next()?.to_owned();
    let mut keys = keys.iter();
    for part in parts {
        whole.push_str(keys.next()?);
        whole.push_str(part);
    }
    Some(whole)
}

/// Vrai si cette adresse peut donner une image pour chaque carré.
pub fn is_complete(address: &str) -> bool {
    let has = |part: &str| address.contains(part);
    let web = address.starts_with("https://") || address.starts_with("http://");
    web && (has("{q}") || has("{z}") && has("{x}") && (has("{y}") || has("{-y}")))
}

/// Adresse de l'image d'un carré.
pub fn of_tile(address: &str, TileId { z, x, y }: TileId) -> String {
    let upward = (1u32 << z) - 1 - y;
    let turn = (x + y) as usize;
    let mut whole = address
        .replace("{z}", &z.to_string())
        .replace("{x}", &x.to_string())
        .replace("{y}", &y.to_string())
        .replace("{-y}", &upward.to_string())
        .replace("{s}", SERVERS[turn % SERVERS.len()])
        .replace("{r}", "");
    if whole.contains("{q}") {
        // Un chiffre par zoom : lequel des quatre quarts.
        let digit = |level: u8| {
            let bit = |v: u32| (v >> level) & 1;
            char::from(b'0' + (bit(x) + 2 * bit(y)) as u8)
        };
        let quarters: String = (0..z).rev().map(digit).collect();
        whole = whole.replace("{q}", &quarters);
    }
    // « {switch:a,b,c} » : des serveurs, nommés un par un.
    while let Some((start, rest)) = whole.split_once("{switch:")
        && let Some((names, end)) = rest.split_once('}')
    {
        let names: Vec<&str> = names.split(',').collect();
        whole = format!("{start}{}{end}", names[turn % names.len()]);
    }
    whole
}

/// Empreinte d'un texte, toujours la même : elle nomme le dossier où garder les images d'une
/// adresse. Calcul de FNV-1a, sur 64 bits.
pub fn digest(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(keys: &[&str]) -> Vec<Option<String>> {
        keys.iter().map(|key| Some((*key).to_owned())).collect()
    }

    #[test]
    fn keys_leave_the_address() {
        let plain = "https://tuiles.exemple.org/{z}/{x}/{y}.png";
        assert_eq!(split(&format!("  {plain} ")), (plain.into(), vec![]));
        for name in ["key", "api_key", "apiKey", "access-token", "TOKEN"] {
            let (address, keys) = split(&format!("{plain}?v=2&{name}=a1B2&style=clair"));
            assert_eq!(address, format!("{plain}?v=2&{name}={{key}}&style=clair"));
            assert_eq!(keys, found(&["a1B2"]));
            // Remise en place, puis retirée encore : la même chose.
            let whole = join(&address, &["a1B2".into()]).unwrap();
            assert_eq!(split(&whole), (address.clone(), keys));
            // Déjà retirée, elle garde sa place.
            assert_eq!(split(&address), (address, vec![None]));
        }
        // Deux clés, accolades écrites autrement, et un nom avec son mot de passe.
        let (address, keys) =
            split("https://moi:secret@a.org/%7Bz%7D/%7bx%7d/{y}?key=un&session=deux");
        assert_eq!(
            address,
            "https://{key}@a.org/{z}/{x}/{y}?key={key}&session={key}"
        );
        assert_eq!(keys, found(&["moi:secret", "un", "deux"]));
        assert_eq!(
            join(&address, &["a".into(), "b".into()]),
            None,
            "il en manque une"
        );
        // « key={q} » est une place, pas une clé.
        assert_eq!(split("https://a.org/?key={q}&token=").1, []);
        // Une seule des deux est nouvelle.
        let (_, keys) = split("https://a.org/{z}/{x}/{y}?key={key}&token=neuf");
        assert_eq!(keys, [None, Some("neuf".into())]);
    }

    #[test]
    fn a_key_is_known_by_its_shape_too() {
        let hex = "0123456789abcdef0123456789abcdef";
        let google = "AIzaSyA-1234567890_abcdefghijklmnopqrs";
        for (address, key) in [
            (format!("https://a.org/{hex}/{{z}}/{{x}}/{{y}}"), hex),
            (
                format!("https://a.org/{{z}}/{{x}}/{{y}}?u={google}"),
                google,
            ),
        ] {
            let (hidden, keys) = split(&address);
            assert_eq!(keys, found(&[key]), "{hidden}");
            assert!(!hidden.contains(key));
        }
        // Le nom d'une carte ou d'une couche n'en est pas une.
        for name in [
            "GEOGRAPHICALGRIDSYSTEMS.PLANIGNV2",
            "0184a2c4-1b2c-4d5e-8f90-abcdef012345",
            "World_Topographic_Map_Reference_Labels",
            "12345678901234567890123456789012",
        ] {
            let address = format!("https://a.org/{name}/{{z}}/{{x}}/{{y}}?LAYER={name}");
            assert_eq!(split(&address), (address, vec![]));
        }
    }

    #[test]
    fn an_address_says_where_each_image_is() {
        let id = TileId::new(3, 5, 2);
        let at = |address| of_tile(address, id);
        assert_eq!(
            at("http://a/{z}/{x}/{y}@2x.png{r}"),
            "http://a/3/5/2@2x.png"
        );
        assert_eq!(at("http://a?x={x}&y={-y}&z={z}"), "http://a?x=5&y=5&z=3");
        // Exemple de la documentation de Bing : carré (3, 5) au zoom 3.
        assert_eq!(
            of_tile("http://a/{q}", TileId::new(3, 3, 5)),
            "http://a/213"
        );
        assert_eq!(at("http://{s}.a/{switch:x,y}/{z}"), "http://b.a/y/3");
        let complete = [
            "https://a/{z}/{x}/{y}",
            "http://a/{z}/{-y}/{x}",
            "https://a/{q}.jpg",
        ];
        assert!(complete.into_iter().all(is_complete));
        let not = [
            "https://a/{z}/{x}",
            "a/{z}/{x}/{y}",
            "",
            "file:///{z}/{x}/{y}",
        ];
        assert!(!not.into_iter().any(is_complete));
    }

    #[test]
    fn a_digest_never_changes() {
        // Valeurs données par les auteurs de ce calcul.
        assert_eq!(digest(""), "cbf29ce484222325");
        assert_eq!(digest("foobar"), "85944171f73967e8");
    }
}
