# Rex application icon

`hanno-terminal.svg` (**Terminal**, the default) is this fork's own drawing, under the
repository's license, and the three PNGs are rendered from it. They are what the launcher,
the packages and Linux notifications use.

The other five `rex-*.svg` files (`rex-bright.svg`, `rex-twilight.svg`, `rex-vibe.svg`,
`rex-shell.svg` and `rex-spookie.svg`) are AI-generated vector recreations from a screenshot
of the Rex app icon picker, made with the prompt "Recreate this icons 1:1 into SVG".

**The artwork of those five belongs to Rex/Superlogical.** Neither this repository's MIT
license nor the dependencies' open-source licenses cover it. If you redistribute or package
this client, check that doing so is acceptable to the icons' owner, or remove those files.

The client uses the selected SVG directly in Settings, About, first launch and empty
panes, and renders a 256 px PNG in memory for Rune's window icon API. Terminal is
the default. On Linux, selecting a tile also updates the standard per-user launcher's
icon in the user's scalable `hicolor` theme; unmarked per-user launchers are updated
in place, while symlinks and custom icons are left alone. On a package install,
choosing a non-default icon creates a marked per-user override from the system
launcher that refreshes on icon changes and at startup (on Nix, after
`nix profile upgrade`, on the next launch), and choosing Terminal removes it so the
package's own icon shows. KDE Plasma is notified to reload its icon theme through
`org.kde.KIconLoader.iconChanged(0)`. `scripts/install-desktop.sh` copies the
native-size PNG files into the user's `hicolor` icon theme under the application ID
`dev.shuv.rex-rune`.

| PNG | SHA-256 |
| --- | --- |
| 32px | `a74852069034ab246fa73f1e0fafd58d0ffbd43294f0a1956e167c0f53980b93` |
| 128px | `50fd217d5dd044510e3862b9d427a88d6a985e91775c9731575114a7e0c827f6` |
| 256px | `e73657f5e9230744ed1b35f8bb9f3f80e173079d8a6fa71d1ea0a5b36c8476c9` |

| SVG | SHA-256 |
| --- | --- |
| `hanno-terminal.svg` | `83a8883c81ba5f98f1c7f471a094e0e7dc8b3610d7843d168fa417dec31789fb` |
| `rex-bright.svg` | `75c4168959d5eba1c1bd336b30c34a5c9423c33ebb0d987c85b56d0bf2aef5b8` |
| `rex-shell.svg` | `c2e4288802dbac0b3ae773f929fbaf1a568d86af59784f450a4d624ed737dd7c` |
| `rex-spookie.svg` | `d12f1d0b461f8dad303da53328dbe2af065651599cf9a37762aa24985cadf6c8` |
| `rex-twilight.svg` | `e9ebbf2bd2614c5edd95ae5d297b20ccc86aac22e7f43d756331edc792ddcd06` |
| `rex-vibe.svg` | `d05312d743dce98473a9f61b054d78ea0e8fcd274a388ce8224d8eac0e4f7a35` |
