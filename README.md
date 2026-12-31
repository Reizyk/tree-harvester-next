# Tree Harvester Next

Whole-tree felling mod for **Minecraft Horizon** (Wasm `.hmod`).

> Inspired by Tree Harvester; an independent clean-room implementation for Horizon sharing no code or assets with it, and not affiliated with or endorsed by its author.

## Features

- **Whole-Tree Felling:** Supports all vanilla Overworld trees (including Poplar and Pale Oak), Nether Crimson & Warped huge fungi (stem-only), and Overworld huge mushrooms.
- **Configurable Shift Modes:** Invert (default: hold Shift to break a single block), Require Shift, or Ignore Shift.
- **Felling Direction & Optional Domino Mode:** Break logs bottom-up or top-down, instantly or gradually block-by-block with a configurable domino speed slider (off by default).
- **Fast Leaf Decay & Falling-Leaf Particles:** Configurable decay speed slider (`1..=32` blocks/tick) with species-matched falling-leaf particles and neighbor-tree leaf protection.
- **Vine & Pale Hanging Moss Clearing:** Automatically clears vines and pale hanging moss attached to felled trees.
- **Auto-Replanting:** Automatically replants 1x1 and 2x2 saplings, fungi, and mushrooms at the base of felled trees.
- **Optional Base Drop Collection:** Gather freshly dropped logs, saplings, apples, and vines neatly at the base of the tree (off by default).
- **Fair Survival Balance:** Requires an axe in survival, respects vanilla Unbreaking, stops at 1 durability to prevent accidental tool breakage, ignores player-placed logs/houses, and applies fair survival hunger exhaustion.
- **In-Game Configuration:** Full Russian (`ru_ru`) and English (`en_us`) localization in **Options > Mods > Tree Harvester Next > Config**.

## Installation

1. Download `tree_harvester_next.hmod` from Releases or the Horizon Launcher.
2. Place `tree_harvester_next.hmod` into your Horizon instance's `mods/` folder.
3. Launch Minecraft Horizon and adjust settings in **Options > Mods > Tree Harvester Next > Config**.

## Building from Source

```bash
cargo horizon-mod build --wasm
```

The compiled bundle is written to `target/horizon-mod/tree_harvester_next.hmod`.

## License & Author

- **Author:** Reizyk
- **License:** [MIT](LICENSE)
