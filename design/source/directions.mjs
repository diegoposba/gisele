// La direction en cours (Gisèle) et ses deux sources. Couleurs en OKLCH : [clarté, saturation, teinte].
import { hex } from './couleur.mjs';

/** Rampe à n classes, interpolée entre des points clés OKLCH. */
export function rampe(cles, n) {
  return Array.from({ length: n }, (_, i) => {
    const p = (i / (n - 1)) * (cles.length - 1);
    const k = Math.min(Math.floor(p), cles.length - 2);
    return hex(cles[k].map((v, j) => v + (cles[k + 1][j] - v) * (p - k)));
  });
}

export const directions = [
  {
    id: 'gisele',
    nom: 'Gisèle',
    phrase:
      'La franchise d’une carte géologique, posée légèrement sur le terrain : ocre, terre, angles vifs, et un rose vif pour dire « c’est ici ».',
    esprit:
      'La base d’Affleurement, avec deux emprunts à Herbier : les panneaux flottants et les palettes Sauge et Racine. L’ocre est réservé aux actions, un rose vif à la sélection.',
    polices: {
      titre: {
        nom: 'Young Serif',
        fichier: 'young-serif',
        graisse: '400',
        credit: 'Bastien Sozeau, NoirBlancRouge',
      },
      texte: {
        nom: 'Bricolage Grotesque',
        fichier: 'bricolage-grotesque',
        graisse: '400 700',
        credit: 'Mathieu Triay',
      },
      mono: {
        nom: 'B612 Mono',
        fichier: 'b612-mono',
        graisse: '400',
        credit: 'Airbus, Intactile Design',
      },
    },
    icones: 'Trait de 2 px, extrémités droites, angles vifs, aplats admis.',
    rayons: { petit: 0, moyen: 0, grand: 0 },
    ombre: {
      clair: '0 1px 2px oklch(0.3 0.05 50 / 0.1), 0 4px 14px oklch(0.3 0.05 50 / 0.1)',
      sombre: '0 1px 2px oklch(0.08 0.01 45 / 0.4), 0 4px 16px oklch(0.08 0.01 45 / 0.35)',
    },
    principes: [
      [
        'Grille',
        'Panneaux de 320 px posés sur la carte, à 16 px des bords. Colonne de couleur de 28 px.',
      ],
      ['Angles', 'Vifs partout.'],
      ['Profondeur', 'Une ombre très légère sous ce qui flotte sur la carte, sans contour.'],
      ['Filets', '1 px entre les rangées des panneaux.'],
      ['Couleur', 'Ocre pour agir, rose vif pour ce qui est sélectionné sur la carte.'],
    ],
    themes: {
      clair: {
        fond: [0.93, 0.018, 72],
        surface: [0.972, 0.01, 75],
        retrait: [0.915, 0.026, 74],
        filet: [0.84, 0.03, 70],
        'filet-fort': [0.45, 0.05, 50],
        texte: [0.25, 0.035, 45],
        'texte-2': [0.46, 0.045, 50],
        accent: [0.77, 0.145, 76],
        'sur-accent': [0.24, 0.04, 45],
        'accent-texte': [0.48, 0.115, 45],
        barre: [0.972, 0.01, 75],
        'sur-barre': [0.25, 0.035, 45],
        choix: [0.89, 0.075, 82],
        // #e91e87 et #910e52, choisis par Diego
        selection: [0.6164, 0.2388, 357.02],
        'selection-contour': [0.4333, 0.1681, 356.95],
        'selection-fond': [0.885, 0.045, 130],
        succes: [0.47, 0.095, 145],
        alerte: [0.5, 0.11, 62],
        erreur: [0.49, 0.17, 25],
      },
      sombre: {
        fond: [0.195, 0.02, 45],
        surface: [0.235, 0.024, 45],
        retrait: [0.29, 0.032, 48],
        filet: [0.36, 0.036, 48],
        'filet-fort': [0.62, 0.055, 60],
        texte: [0.93, 0.02, 78],
        'texte-2': [0.75, 0.04, 68],
        accent: [0.77, 0.14, 76],
        'sur-accent': [0.22, 0.04, 45],
        'accent-texte': [0.81, 0.125, 76],
        barre: [0.235, 0.024, 45],
        'sur-barre': [0.93, 0.02, 78],
        choix: [0.375, 0.065, 62],
        selection: [0.6164, 0.2388, 357.02],
        'selection-contour': [0.4333, 0.1681, 356.95],
        'selection-fond': [0.36, 0.045, 138],
        succes: [0.79, 0.11, 140],
        alerte: [0.86, 0.12, 95],
        erreur: [0.73, 0.14, 25],
      },
    },
    carto: {
      sequentielles: [
        [
          'Ocre',
          [
            [0.955, 0.035, 92],
            [0.77, 0.14, 72],
            [0.52, 0.13, 42],
            [0.31, 0.07, 28],
          ],
        ],
        [
          'Racine',
          [
            [0.95, 0.03, 88],
            [0.75, 0.11, 70],
            [0.36, 0.09, 38],
          ],
        ],
        [
          'Sauge',
          [
            [0.95, 0.03, 108],
            [0.72, 0.08, 132],
            [0.34, 0.06, 150],
          ],
        ],
        [
          'Marne',
          [
            [0.94, 0.02, 100],
            [0.67, 0.06, 197],
            [0.3, 0.05, 232],
          ],
        ],
        [
          'Braise',
          [
            [0.96, 0.045, 100],
            [0.84, 0.14, 78],
            [0.66, 0.19, 42],
            [0.48, 0.16, 27],
            [0.29, 0.085, 15],
          ],
        ],
        [
          'Lagune',
          [
            [0.96, 0.06, 105],
            [0.82, 0.11, 145],
            [0.64, 0.105, 188],
            [0.45, 0.09, 230],
            [0.28, 0.07, 250],
          ],
        ],
      ],
      divergente: [
        'Terre et ardoise',
        [
          [0.41, 0.115, 35],
          [0.72, 0.12, 60],
          [0.95, 0.018, 85],
        ],
        [
          [0.95, 0.018, 85],
          [0.71, 0.055, 205],
          [0.38, 0.055, 232],
        ],
      ],
      autresDivergentes: [
        [
          'Grenat et lagon',
          [
            [0.36, 0.145, 14],
            [0.68, 0.13, 20],
            [0.95, 0.018, 85],
          ],
          [
            [0.95, 0.018, 85],
            [0.71, 0.09, 205],
            [0.42, 0.068, 205],
          ],
        ],
      ],
      // Pour une densité de points : la première est celle des cartes de chaleur habituelles, adoucie.
      densites: [
        ['Spectre', ['#3d6cb4', '#4fb0c6', '#86cb84', '#f7dd62', '#ee9546', '#c4322b']],
        ['Crépuscule', ['#fcf4c0', '#fadcaa', '#f2bdb0', '#d9a3c3', '#b48fcb', '#9079bd']],
      ],
      qualitative: [
        '#d59530',
        '#94422d',
        '#357685',
        '#79874b',
        '#ddb59b',
        '#85baba',
        '#633a40',
        '#e4db87',
      ],
      // Proposées en plus de la première, « Terroir ». Trouvées en cherchant le plus grand écart
      // entre leurs couleurs, toutes visions confondues (verifier.mjs).
      autresQualitatives: [
        [
          'Marché',
          ['#d97511', '#0d5d79', '#bc3d2d', '#6b9f5e', '#f2d846', '#93cfec', '#ffada1', '#1c3338'],
        ],
        [
          'Lavis',
          ['#cf8447', '#66899d', '#ac543f', '#809273', '#f8d984', '#caf1ee', '#fab0a1', '#825558'],
        ],
        [
          'Vitrail',
          ['#b77716', '#0f628d', '#760800', '#596d41', '#cdad45', '#388d97', '#925267', '#0b3741'],
        ],
      ],
      // Neuf couleurs pour croiser deux nombres, du faible au fort : le premier nombre d'une couleur à
      // la suivante, le second de trois en trois. Les quatre coins servent aux grilles de deux sur
      // deux. Trouvées en cherchant des dégradés réguliers dont toutes les couleurs restent
      // distinctes, toutes visions confondues (verifier.mjs).
      bivariees: [
        [
          'Ocre et ardoise',
          [
            ['#fcf3dd', '#f6bf89', '#ea8a18'],
            ['#a0bec9', '#9a8a7a', '#8c5628'],
            ['#3f89b1', '#445665', '#392620'],
          ],
        ],
        [
          'Or et marine',
          [
            ['#fcf3dd', '#f8dd97', '#f5c339'],
            ['#96b4c3', '#8c9b84', '#83813e'],
            ['#2876a5', '#1b5c69', '#124230'],
          ],
        ],
        [
          'Corail et bleu',
          [
            ['#fcf3dd', '#fab69d', '#ef755e'],
            ['#a2c0d5', '#9f858d', '#91494a'],
            ['#428cc7', '#4a5578', '#3d2131'],
          ],
        ],
        [
          'Brique et lagon',
          [
            ['#fcf3dd', '#e8a188', '#c94b33'],
            ['#9fcbc9', '#958178', '#7b3632'],
            ['#30a4ab', '#425f66', '#341f29'],
          ],
        ],
        [
          'Grenat et sapin',
          [
            ['#fcf3dd', '#eda19d', '#d44959'],
            ['#9cc5c1', '#978074', '#7f3a3c'],
            ['#2f9c92', '#3c5e5a', '#34261b'],
          ],
        ],
      ],
      // Entités sans valeur.
      sansValeur: '#d6d2c8',
    },
  },
  {
    id: 'herbier',
    nom: 'Herbier',
    phrase:
      'Une planche de botaniste : papier clair, belle lettre à empattements, vert sauge. La carte est le spécimen, l’interface en est l’étiquette.',
    esprit:
      'La plus proche de Felt par la chaleur et l’air, mais le vert sauge y tient la place du noir et de l’orange, et les légendes sont en italique, comme sur une planche d’herbier.',
    polices: {
      titre: {
        nom: 'Newsreader',
        fichier: 'newsreader',
        graisse: '400 700',
        italique: 'newsreader-italique',
        credit: 'Production Type',
      },
      texte: {
        nom: 'Hanken Grotesk',
        fichier: 'hanken-grotesk',
        graisse: '400 700',
        credit: 'Alfredo Marco Pradil',
      },
      mono: {
        nom: 'Reddit Mono',
        fichier: 'reddit-mono',
        graisse: '400 600',
        credit: 'Reddit, Inc.',
      },
    },
    icones: 'Trait de 1,5 px, extrémités et angles arrondis, courbes souples.',
    rayons: { petit: 4, moyen: 6, grand: 10 },
    ombre: {
      clair: '0 1px 2px oklch(0.3 0.03 130 / 0.10), 0 6px 18px oklch(0.3 0.03 130 / 0.12)',
      sombre: '0 1px 2px oklch(0.1 0.01 140 / 0.5), 0 8px 22px oklch(0.1 0.01 140 / 0.45)',
    },
    principes: [
      ['Grille', 'Panneaux de 304 px posés sur la carte, à 16 px des bords.'],
      ['Rayons', '4 px pour les champs, 6 px pour les boutons, 10 px pour les panneaux.'],
      [
        'Profondeur',
        'Une seule ombre, courte et teintée de vert, réservée à ce qui flotte sur la carte.',
      ],
      ['Filets', 'Rares : les groupes se séparent par le blanc.'],
    ],
    themes: {
      clair: {
        fond: [0.955, 0.014, 90],
        surface: [0.985, 0.008, 90],
        retrait: [0.935, 0.019, 98],
        filet: [0.885, 0.018, 105],
        'filet-fort': [0.6, 0.025, 120],
        texte: [0.27, 0.022, 135],
        'texte-2': [0.48, 0.025, 130],
        accent: [0.47, 0.055, 138],
        'sur-accent': [0.985, 0.01, 95],
        'accent-texte': [0.46, 0.06, 138],
        barre: [0.985, 0.008, 90],
        'sur-barre': [0.27, 0.022, 135],
        choix: [0.895, 0.032, 118],
        selection: [0.42, 0.09, 242],
        succes: [0.48, 0.1, 150],
        alerte: [0.52, 0.105, 70],
        erreur: [0.5, 0.15, 28],
      },
      sombre: {
        fond: [0.215, 0.012, 118],
        surface: [0.262, 0.014, 118],
        retrait: [0.312, 0.018, 120],
        filet: [0.345, 0.02, 140],
        'filet-fort': [0.58, 0.03, 135],
        texte: [0.93, 0.014, 105],
        'texte-2': [0.745, 0.024, 120],
        accent: [0.78, 0.06, 130],
        'sur-accent': [0.23, 0.025, 130],
        'accent-texte': [0.81, 0.06, 128],
        barre: [0.262, 0.014, 118],
        'sur-barre': [0.93, 0.014, 105],
        choix: [0.37, 0.035, 128],
        selection: [0.83, 0.09, 220],
        succes: [0.79, 0.11, 150],
        alerte: [0.82, 0.11, 80],
        erreur: [0.74, 0.12, 28],
      },
    },
    carto: {
      sequentielles: [
        [
          'Racine',
          [
            [0.95, 0.03, 88],
            [0.75, 0.11, 70],
            [0.36, 0.09, 38],
          ],
        ],
        [
          'Sauge',
          [
            [0.95, 0.03, 108],
            [0.72, 0.08, 132],
            [0.34, 0.06, 150],
          ],
        ],
      ],
      divergente: [
        'Racine et rivière',
        [
          [0.42, 0.11, 40],
          [0.72, 0.1, 62],
          [0.955, 0.012, 98],
        ],
        [
          [0.955, 0.012, 98],
          [0.73, 0.06, 215],
          [0.41, 0.075, 236],
        ],
      ],
      qualitative: [
        '#4d714f',
        '#cf9947',
        '#457d9d',
        '#994023',
        '#a4b686',
        '#79afbd',
        '#714359',
        '#eed1bd',
      ],
    },
  },
  {
    id: 'affleurement',
    nom: 'Affleurement',
    phrase:
      'La carte géologique et les carrières de Roussillon : ocre franc, aplats, couches empilées bord à bord. Rien ne flotte, tout repose.',
    esprit:
      'La plus affirmée. Chaque couche porte sa couleur dans une colonne continue à gauche, comme un relevé de terrain montre l’empilement des strates.',
    polices: {
      titre: {
        nom: 'Young Serif',
        fichier: 'young-serif',
        graisse: '400',
        credit: 'Bastien Sozeau, NoirBlancRouge',
      },
      texte: {
        nom: 'Bricolage Grotesque',
        fichier: 'bricolage-grotesque',
        graisse: '400 700',
        credit: 'Mathieu Triay',
      },
      mono: {
        nom: 'B612 Mono',
        fichier: 'b612-mono',
        graisse: '400',
        credit: 'Airbus, Intactile Design',
      },
    },
    icones: 'Trait de 2 px, extrémités droites, angles vifs, aplats admis.',
    rayons: { petit: 0, moyen: 0, grand: 0 },
    ombre: { clair: 'none', sombre: 'none' },
    principes: [
      ['Grille', 'Panneaux de 320 px ancrés sur toute la hauteur, colonne de couleur de 28 px.'],
      ['Rayons', 'Aucun : les angles sont vifs partout.'],
      ['Profondeur', 'Aucune ombre. Les plans se distinguent par l’aplat et par un filet brun.'],
      ['Filets', 'Structurants : 1 px entre les rangées, 2 px entre les panneaux.'],
    ],
    themes: {
      clair: {
        fond: [0.93, 0.018, 72],
        surface: [0.972, 0.01, 75],
        retrait: [0.915, 0.026, 74],
        filet: [0.84, 0.03, 70],
        'filet-fort': [0.45, 0.05, 50],
        texte: [0.25, 0.035, 45],
        'texte-2': [0.46, 0.045, 50],
        accent: [0.77, 0.145, 76],
        'sur-accent': [0.24, 0.04, 45],
        'accent-texte': [0.48, 0.115, 45],
        barre: [0.77, 0.145, 76],
        'sur-barre': [0.24, 0.04, 45],
        choix: [0.89, 0.075, 82],
        selection: [0.42, 0.12, 255],
        succes: [0.47, 0.095, 145],
        alerte: [0.5, 0.11, 62],
        erreur: [0.49, 0.17, 25],
      },
      sombre: {
        fond: [0.195, 0.02, 45],
        surface: [0.235, 0.024, 45],
        retrait: [0.29, 0.032, 48],
        filet: [0.36, 0.036, 48],
        'filet-fort': [0.62, 0.055, 60],
        texte: [0.93, 0.02, 78],
        'texte-2': [0.75, 0.04, 68],
        accent: [0.77, 0.14, 76],
        'sur-accent': [0.22, 0.04, 45],
        'accent-texte': [0.81, 0.125, 76],
        barre: [0.31, 0.055, 50],
        'sur-barre': [0.93, 0.03, 80],
        choix: [0.375, 0.065, 62],
        selection: [0.8, 0.105, 225],
        succes: [0.79, 0.11, 140],
        alerte: [0.86, 0.12, 95],
        erreur: [0.73, 0.14, 25],
      },
    },
    carto: {
      sequentielles: [
        [
          'Ocre',
          [
            [0.955, 0.035, 92],
            [0.77, 0.14, 72],
            [0.52, 0.13, 42],
            [0.31, 0.07, 28],
          ],
        ],
        [
          'Marne',
          [
            [0.94, 0.02, 100],
            [0.67, 0.06, 197],
            [0.3, 0.05, 232],
          ],
        ],
      ],
      divergente: [
        'Terre et ardoise',
        [
          [0.41, 0.115, 35],
          [0.72, 0.12, 60],
          [0.95, 0.018, 85],
        ],
        [
          [0.95, 0.018, 85],
          [0.71, 0.055, 205],
          [0.38, 0.055, 232],
        ],
      ],
      qualitative: [
        '#d59530',
        '#94422d',
        '#357685',
        '#79874b',
        '#ddb59b',
        '#85baba',
        '#633a40',
        '#e4db87',
      ],
    },
  },
];
