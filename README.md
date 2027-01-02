# Bin Maker for SolidCraft

A SolidCraft plugin that adds one Gridfinity bin per run. Built for SolidCraft 0.71.0 (WIT `craft:plugin@0.2.0`).

| Field | Meaning |
|---|---|
| Length, Width | units of 42 mm |
| Height | units of 7 mm, without the lip. The line below the field shows the total height in mm, with the lip if there is one |
| Stackable | adds a 4 mm lip on top; off gives a flat rim. The feet stay either way |
| Solid block | inside stays filled, for your own pockets |
| Wall, Floor | mm; the floor is measured above the feet (1.25 mm puts it at 6 mm, as in the ALEX bins) |
| Compartments | count along the length and the width; dividers are as thick as the wall |
| Magnet holes | 4 per foot, 6.5 x 2.4 mm |

## Install

SolidCraft: Preferences › Plugins › Install plugin…, choose `bin-maker.zip`. It asks for no permissions.
The button **Bin** is then in the Plugins group of the Model tab.

## Change a bin later

- Sizes: **Parameters**, `Bin1_Length`, `Bin1_Width`, `Bin1_Height`, `Bin1_Wall`, `Bin1_Floor`, `Bin1_Columns`, `Bin1_Rows`.
  The comment of `Bin1_Wall` gives its range: a stackable bin made with a wall under 2.6 mm has a slope under the
  lip, which needs the wall to stay under 2.6 mm.
- Stackable off: suppress the timeline folder `Bin1 stacking lip`. Stackable on, solid block or magnets: make a new bin.
- `Gridfinity_Pitch` and `Gridfinity_Gap` are shared by all bins in the design.

A new bin goes to the right of what is there, with one free grid column. The time grows with the number of cells:
about 1 s for 2x1, 3 s for 4x3, 8 s for 10x6 (mostly the feet).

## Develop

```sh
(cd src-plugin && cargo test)   # the line under the height field
./build.sh          # component, plugin check, bin-maker.zip
python3 check.py    # about 15 s: plugin tests, later parameter changes, lip off, stacking
```

`check.py` writes the cases in `bin-maker/tests` and works out the expected volumes itself, so a wrong shape shows up
even when SolidCraft reports a closed body. `check-out/` keeps the resulting designs.

Trap: a sketch corner is only fixed when its expression names a parameter. With plain numbers the sketch keeps
2 degrees of freedom and the bin gets the wrong shape after a parameter change, without any error.

`src-plugin/wit/plugin.wit` is copied from SolidCraft v0.71.0 (MIT OR Apache-2.0). Copy it again when a SolidCraft update refuses the plugin.

## License

Apache-2.0, see `LICENSE` and `NOTICE`. An independent plugin, not made or endorsed by the SolidCraft maintainers.
