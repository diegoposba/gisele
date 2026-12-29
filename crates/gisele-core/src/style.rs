//! Aspect d'une couche : couleurs, épaisseurs et tailles, les mêmes pour toutes ses entités.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

/// Bornes des réglages, en pixels logiques. Les mêmes que dans `ui/src/style.ts`.
const OUTLINE_WIDTH: RangeInclusive<f32> = 0.0..=10.0;
const LINE_WIDTH: RangeInclusive<f32> = 0.5..=20.0;
const POINT_SIZE: RangeInclusive<f32> = 2.0..=40.0;
const RING_WIDTH: RangeInclusive<f32> = 0.0..=5.0;

/// Part de la lumière que garde un contour assorti : la couleur de la couche, assombrie.
const OUTLINE_SHADE: f64 = 0.35;

/// Contour des entités qui ont chacune leur couleur : il ne peut en suivre aucune. La même que dans
/// `ui/src/style.ts`.
const NEUTRAL: [u8; 3] = [0x4d, 0x49, 0x43];

/// Couleurs en sRGB. Une couche de géométries mélangées se sert de tous les réglages.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerStyle {
    /// Intérieur des polygones, lignes et points.
    pub color: [u8; 3],
    /// Intérieur des polygones, en pour cent.
    pub fill_opacity: u8,
    /// Contour des polygones.
    pub outline: [u8; 3],
    /// Le contour suit la couleur de la couche.
    pub outline_matched: bool,
    pub outline_width: f32,
    pub line_width: f32,
    /// Diamètre d'un point, sans son contour.
    pub point_size: f32,
    /// Contour des points.
    pub ring: [u8; 3],
    pub ring_width: f32,
}

impl LayerStyle {
    /// Aspect d'une couche à son ouverture.
    pub fn new(color: [u8; 3]) -> Self {
        Self {
            color,
            // Le fond de carte reste lisible dessous.
            fill_opacity: 55,
            outline: shaded(color),
            outline_matched: true,
            outline_width: 1.0,
            line_width: 2.0,
            point_size: 9.0,
            ring: [252, 249, 240],
            ring_width: 1.5,
        }
    }

    /// Le même, avec des réglages dans leurs bornes et un contour assorti s'il doit l'être.
    pub fn settled(self) -> Self {
        let within =
            |value: f32, range: RangeInclusive<f32>| value.clamp(*range.start(), *range.end());
        Self {
            fill_opacity: self.fill_opacity.min(100),
            outline: if self.outline_matched {
                shaded(self.color)
            } else {
                self.outline
            },
            outline_width: within(self.outline_width, OUTLINE_WIDTH),
            line_width: within(self.line_width, LINE_WIDTH),
            point_size: within(self.point_size, POINT_SIZE),
            ring_width: within(self.ring_width, RING_WIDTH),
            ..self
        }
    }

    /// Le même, pour des entités qui ont chacune leur couleur.
    pub fn for_many(self) -> Self {
        Self {
            outline: if self.outline_matched {
                NEUTRAL
            } else {
                self.outline
            },
            ..self
        }
    }
}

/// Convertit une couleur sRGB 8 bits (celle des maquettes) en valeurs linéaires (celles du calcul).
pub fn srgb_to_linear(rgb: [u8; 3]) -> [f64; 3] {
    rgb.map(|c| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn linear_to_srgb(rgb: [f64; 3]) -> [u8; 3] {
    rgb.map(|c| {
        let c = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (c * 255.0).round() as u8
    })
}

fn shaded(color: [u8; 3]) -> [u8; 3] {
    linear_to_srgb(srgb_to_linear(color).map(|c| c * OUTLINE_SHADE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OCHRE: [u8; 3] = [0xd5, 0x95, 0x30];

    #[test]
    fn colors_survive_the_linear_conversion() {
        for c in 0..=255 {
            assert_eq!(linear_to_srgb(srgb_to_linear([c; 3])), [c; 3]);
        }
    }

    #[test]
    fn an_outline_shared_by_many_colors_follows_none() {
        let opened = LayerStyle::new(OCHRE);
        assert_eq!(opened.for_many().outline, NEUTRAL);
        let chosen = LayerStyle {
            outline: [1, 2, 3],
            outline_matched: false,
            ..opened
        };
        assert_eq!(chosen.for_many(), chosen);
    }

    #[test]
    fn a_matched_outline_follows_the_color_until_one_is_chosen() {
        let opened = LayerStyle::new(OCHRE);
        assert_eq!(opened.settled(), opened);
        let blue = LayerStyle {
            color: [53, 118, 133],
            ..opened
        };
        assert_eq!(blue.settled().outline, shaded(blue.color));
        assert_ne!(blue.settled().outline, opened.outline);
        let chosen = LayerStyle {
            outline: [255; 3],
            outline_matched: false,
            ..blue
        };
        assert_eq!(chosen.settled(), chosen);
    }

    #[test]
    fn settings_stay_within_bounds() {
        let wild = LayerStyle {
            fill_opacity: 250,
            outline_width: -3.0,
            line_width: 0.0,
            point_size: 1e9,
            ring_width: 80.0,
            ..LayerStyle::new(OCHRE)
        };
        let settled = wild.settled();
        assert_eq!(settled.fill_opacity, 100);
        assert_eq!(settled.outline_width, 0.0);
        assert_eq!(settled.line_width, 0.5);
        assert_eq!(settled.point_size, 40.0);
        assert_eq!(settled.ring_width, 5.0);
    }

    /// L'interface lit et écrit ces champs par leur nom : ce test fige le contrat.
    #[test]
    fn a_style_matches_what_the_interface_reads() {
        let json = r#"{"color":[213,149,48],"fillOpacity":55,"outline":[133,91,26],"outlineMatched":true,"outlineWidth":1.0,"lineWidth":2.0,"pointSize":9.0,"ring":[252,249,240],"ringWidth":1.5}"#;
        assert_eq!(
            serde_json::to_string(&LayerStyle::new(OCHRE)).unwrap(),
            json
        );
        // La page écrit « 1 », et non « 1.0 ».
        let read: LayerStyle = serde_json::from_str(&json.replace(".0", "")).unwrap();
        assert_eq!(read, LayerStyle::new(OCHRE));
    }
}
