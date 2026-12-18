# Third-party notices

yagni-commander includes the following third-party material.

## About box picture

`crates/yagni-commander/assets/about.jpg` was generated with Google's Nano Banana image model (Gemini) and scaled to 1024x256. `docs/yagni-front.png`, the landing page's banner, is the same picture at its own 320x80 pixel grid. Google claims no ownership of generated content (Gemini API Additional Terms). No copyright is claimed for it.

## Symbols Nerd Font Mono

`crates/yagni-commander/assets/fonts/SymbolsNerdFontMono-Regular.ttf`, from Nerd Fonts v3.5.1 (https://github.com/ryanoasis/nerd-fonts). Copyright (c) 2014 Ryan L McIntyre, MIT License (`crates/yagni-commander/assets/fonts/LICENSE`).

Modified: the character `m` is mapped to the font's empty `nonmarkingreturn` glyph, because gpui's Linux text system ignores fonts without an `m`. `scripts/patch-icon-font.py` makes this change from the release archive. No glyph was added, removed or changed.

The font contains glyphs from these icon sets, each under its own license:

| Icon set | Source | License |
|---|---|---|
| Codicons | https://github.com/microsoft/vscode-codicons | CC BY 4.0 |
| Devicons | https://github.com/devicons/devicon | MIT |
| Font Awesome | https://github.com/FortAwesome/Font-Awesome | CC BY 4.0 |
| Font Awesome Extension | https://github.com/AndreLZGava/font-awesome-extension | MIT |
| Font Logos | https://github.com/lukas-w/font-logos | Unlicense |
| Material Design Icons | https://github.com/Templarian/MaterialDesign-Font | Apache 2.0 |
| Octicons | https://github.com/primer/octicons | MIT |
| Seti UI | https://github.com/jesseweed/seti-ui | MIT |
| Pomicons | https://github.com/gabrielelana/pomicons | OFL 1.1 |
| Powerline Extra Symbols | https://github.com/ryanoasis/powerline-extra-symbols | MIT |
| Powerline Symbols | https://github.com/powerline/powerline | MIT |
| IEC Power Symbols | https://github.com/jloughry/Unicode | MIT |
| Weather Icons | https://github.com/erikflowers/weather-icons | OFL 1.1 |

## JetBrains Mono

`crates/yagni-commander/assets/fonts/JetBrainsMonoNL-Regular.ttf`, from JetBrains Mono v2.304 (https://github.com/JetBrains/JetBrainsMono), unchanged. Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono). SIL Open Font License 1.1 (`crates/yagni-commander/assets/fonts/JetBrainsMono-OFL.txt`).

## nvim-web-devicons

`crates/yagni-commander-core/src/icons/table.rs` is generated from nvim-web-devicons v0.100 (https://github.com/nvim-tree/nvim-web-devicons) by `scripts/gen-icons.py`. MIT License, Copyright (c) 2023 nvim-tree.

## Highlight queries

`crates/yagni-commander/assets/queries/` holds tree-sitter queries that the F3 viewer's source mode adds to gpui-component's, or registers in place of them:

| File | Source | License |
|---|---|---|
| `jsx-highlights.scm` | tree-sitter-javascript 0.23.1 (https://github.com/tree-sitter/tree-sitter-javascript), `queries/highlights-jsx.scm`, unchanged. Authors: Max Brunsfeld, Amaan Qureshi | MIT |
| `erb-injections.scm` | tree-sitter-embedded-template 0.23.2 (https://github.com/tree-sitter/tree-sitter-embedded-template), `queries/injections-erb.scm`, unchanged. Authors: Max Brunsfeld, Amaan Qureshi | MIT |
