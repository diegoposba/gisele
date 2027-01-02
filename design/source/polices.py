# Polices de Gisèle pour les étiquettes de la carte, dans `crates/gisele-render/polices` : une par
# graisse, au dessin prévu pour les petites tailles. Demande Python, `fonttools` et `brotli`.
#
# `python design/source/polices.py BricolageGrotesque[opsz,wdth,wght].ttf` : le fichier complet, à
# prendre dans https://github.com/google/fonts/tree/main/ofl/bricolagegrotesque
import sys
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
ICI = Path(__file__).resolve().parents[2]
SORTIE = ICI / 'crates/gisele-render/polices'
N={200:'ExtraLight',300:'Light',400:'Regular',500:'Medium',600:'SemiBold',700:'Bold',800:'ExtraBold'}
def name(t,family,style,weight):
    n=t['name']; n.names=[r for r in n.names if r.nameID in (0,5,8,9,11,13,14)]
    full=family if style=='Regular' else f'{family} {style}'
    base=style in('Regular','Bold')
    for i,v in((1,family if base else full),(2,style if base else 'Regular'),(3,f'Gisele {full}'),(4,full),(6,full.replace(' ','') if style!='Regular' else family.replace(' ','')+'-Regular'),(16,family),(17,style)): n.setName(v,i,3,1,0x409)
    t['OS/2'].usWeightClass=weight
    t['OS/2'].fsSelection=(t['OS/2'].fsSelection&~0x61)|(0x40 if weight==400 else 0x20 if weight==700 else 0)
    t['head'].macStyle=1 if weight==700 else 0
for w,s in N.items():
    t=instantiateVariableFont(TTFont(sys.argv[1]),{'opsz':14,'wdth':100,'wght':w}); name(t,'Bricolage Grotesque',s,w)
    t.flavor=None; t.save(SORTIE / f'bricolage-grotesque-{w}.ttf')
for f in ('young-serif', 'b612-mono'):
    t = TTFont(ICI / f'design/polices/{f}.woff2'); t.flavor=None; t.save(SORTIE / f'{f}.ttf')
