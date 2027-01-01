# Gisèle

SIG de bureau libre et gratuit pour Windows et macOS, avec un moteur cartographique natif en Rust et wgpu.

*Open source desktop GIS for Windows and macOS, with a native map engine written in Rust and wgpu.*

**Projet en tout début de développement, pas encore utilisable.** Voir la [roadmap](docs/ROADMAP.md).

## Développer

Prérequis : [Rust](https://rustup.rs) 1.93 ou plus récent, [Node.js](https://nodejs.org) 24, [pnpm](https://pnpm.io) 10 et les [prérequis de Tauri](https://v2.tauri.app/start/prerequisites/).

```sh
pnpm install
pnpm tauri dev
```

Compiler laisse plusieurs gigaoctets dans `target`. `pnpm tauri dev` y fait le ménage de lui-même au-delà de 12 Go ; `pnpm clean` l'efface tout de suite, et la compilation suivante est plus longue. Ne pas lancer `cargo clean` sans option : il viderait aussi `target/essais`.

## Licence

[MIT](LICENSE)
