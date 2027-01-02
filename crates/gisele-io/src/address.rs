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

pub fn is_web(address: &str) -> bool {
    address.starts_with("https://") || address.starts_with("http://")
}

/// Ce que demande une adresse, et non où : ces réglages changent d'une demande à l'autre.
const ASKED: [&str; 4] = ["service", "request", "version", "acceptversions"];

/// Ajoute des réglages à une adresse, à la place de ceux du même nom.
pub fn with_parameters<'a>(
    address: &str,
    added: impl IntoIterator<Item = (&'a str, String)>,
) -> String {
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let added: Vec<(&str, String)> = added.into_iter().collect();
    let name = |pair: &str| pair.split('=').next().unwrap_or_default().to_owned();
    let kept = query.split('&').filter(|pair| {
        let replaced = |(own, _): &(&str, String)| own.eq_ignore_ascii_case(&name(pair));
        !pair.is_empty() && !added.iter().any(replaced)
    });
    let added = added.iter().map(|(name, value)| format!("{name}={value}"));
    let all: Vec<String> = kept.map(str::to_owned).chain(added).collect();
    if all.is_empty() {
        return path.to_owned();
    }
    format!("{path}?{}", all.join("&"))
}

/// Vrai si cette adresse est celle d'un fichier tout prêt, et non d'un service à interroger.
fn is_file(address: &str) -> bool {
    let path = address.split('?').next().unwrap_or_default();
    path.to_ascii_lowercase().ends_with(".xml")
}

/// Type que nomme l'adresse d'un service : « WMS » ou « WMTS ». `None` : elle ne le dit pas.
pub fn kind(address: &str) -> Option<String> {
    let (_, query) = address.split_once('?')?;
    let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    let (_, value) = pairs.find(|(name, _)| name.eq_ignore_ascii_case("service"))?;
    Some(value.to_ascii_uppercase()).filter(|value| !value.is_empty())
}

/// Adresse d'un service, telle qu'on la garde : sans la demande que l'on a pu copier avec elle.
/// `kind` : son type, si on le connaît.
pub fn of_service(address: &str, kind: Option<&str>) -> String {
    if is_file(address) {
        return address.to_owned();
    }
    let plain = endpoint(address, address);
    match kind {
        Some(kind) => with_parameters(&plain, [("SERVICE", kind.to_owned())]),
        None => plain,
    }
}

/// Adresse où demander à un service la liste de ses couches.
pub fn of_list(address: &str, kind: &str, version: &str) -> String {
    if is_file(address) {
        return address.to_owned();
    }
    let asked = [
        ("SERVICE", kind),
        ("REQUEST", "GetCapabilities"),
        ("VERSION", version),
    ];
    let asked = asked.map(|(name, value)| (name, value.to_owned()));
    with_parameters(&endpoint(address, address), asked)
}

/// Adresse que donne un service, telle que l'on peut s'en servir. `asked` : celle où il a répondu,
/// avec la clé de l'utilisateur.
pub fn reachable(told: &str, asked: &str) -> String {
    let parts = |address: &str| {
        let (scheme, rest) = address.split_once("://").unwrap_or(("https", address));
        let end = rest.find(['/', '?']).unwrap_or(rest.len());
        let (host, path) = rest.split_at(end);
        (scheme.to_owned(), host.to_owned(), path.to_owned())
    };
    let (scheme, host, path) = parts(asked);
    let (told_scheme, told_host, told_path) = parts(if is_web(told) { told } else { asked });
    let starts = |host: &str, starts: &[&str]| {
        let host = host.rsplit('@').next().unwrap_or_default();
        starts.iter().any(|start| host.starts_with(start))
    };
    let itself = ["localhost", "127."];
    let inner = ["localhost", "127.", "10.", "192.168."];
    let (_, query) = path.split_once('?').unwrap_or((&path, ""));
    // Beaucoup de serveurs, derrière un autre, donnent une adresse qui ne vaut que chez eux.
    let lost = starts(&told_host, &itself) || starts(&told_host, &inner) && !starts(&host, &inner);
    let whole = if lost || told_host == host {
        format!("{scheme}://{host}{told_path}")
    } else {
        format!("{told_scheme}://{told_host}{told_path}")
    };
    let mine = query.split('&').filter_map(|pair| pair.split_once('='));
    let mine = mine.filter(|(name, _)| !ASKED.contains(&&*name.to_ascii_lowercase()));
    with_parameters(&whole, mine.map(|(name, value)| (name, value.to_owned())))
}

/// La même, sans ce qu'on y demande.
pub fn endpoint(told: &str, asked: &str) -> String {
    let whole = reachable(told, asked);
    let (path, query) = whole.split_once('?').unwrap_or((&whole, ""));
    let kept = query.split('&').filter(|pair| {
        let name = pair.split('=').next().unwrap_or_default();
        !name.is_empty() && !ASKED.contains(&&*name.to_ascii_lowercase())
    });
    let kept: Vec<&str> = kept.collect();
    if kept.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", kept.join("&"))
    }
}

/// Vrai si cette adresse peut donner une image pour chaque carré.
pub fn is_complete(address: &str) -> bool {
    let has = |part: &str| address.contains(part);
    is_web(address) && (has("{q}") || has("{z}") && has("{x}") && (has("{y}") || has("{-y}")))
}

/// Adresse de l'image d'un carré.
pub fn of_tile(address: &str, TileId { z, x, y }: TileId) -> String {
    let upward = (1u32 << z).saturating_sub(1 + y);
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

/// Écrit un nom dans une adresse : ses espaces, accents et signes y prennent leur code.
pub fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b':' | b',' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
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

    #[test]
    fn a_service_is_asked_where_it_answered() {
        let asked = "https://cartes.fr/ows?map=un&key=CLE&REQUEST=GetCapabilities&Service=WMS";
        for (told, expected) in [
            // Derrière un autre serveur, il ne connaît pas toujours sa vraie adresse.
            (
                "http://localhost:8080/geoserver/ows?",
                "https://cartes.fr/geoserver/ows?map=un&key=CLE",
            ),
            (
                "http://cartes.fr/wms?SERVICE=WMS&",
                "https://cartes.fr/wms?map=un&key=CLE",
            ),
            (
                "https://tuiles.fr/wms",
                "https://tuiles.fr/wms?map=un&key=CLE",
            ),
            ("", "https://cartes.fr/ows?map=un&key=CLE"),
        ] {
            assert_eq!(endpoint(told, asked), expected);
        }
        assert_eq!(
            endpoint("https://a.fr/wms?", "https://a.fr/wms"),
            "https://a.fr/wms"
        );
        let legend = "https://a.fr/legendes/eau.png";
        assert_eq!(reachable(legend, "https://b.fr/wms?SERVICE=WMS"), legend);
        // Une demande entière, copiée du navigateur.
        let copied = "https://a.fr/wmts?request=GetCapabilities&key={key}&version=1.0.0";
        assert_eq!(
            of_service(copied, Some("WMTS")),
            "https://a.fr/wmts?key={key}&SERVICE=WMTS"
        );
        assert_eq!(
            of_list("https://a.fr/wmts", "WMTS", "1.0.0"),
            "https://a.fr/wmts?SERVICE=WMTS&REQUEST=GetCapabilities&VERSION=1.0.0"
        );
        let file = "https://a.fr/1.0.0/WMTSCapabilities.xml?key=CLE";
        assert_eq!(of_list(file, "WMTS", "1.0.0"), file);
        let added = with_parameters(
            "https://a.fr/wms?map=1&layer=x",
            [("LAYER", encode("né à"))],
        );
        assert_eq!(added, "https://a.fr/wms?map=1&LAYER=n%C3%A9%20%C3%A0");
    }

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
