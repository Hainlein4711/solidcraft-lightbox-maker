# Lightbox Maker

3D-printable backlit LED lightbox and signage generator for SolidCraft. Creates separate printable shell and diffuser faceplate bodies ready for multi-color filament printing.

![Lightbox Maker overview](images/workshop-card.png)

## Demo

![Lightbox & LED Sign Maker Demo](images/demo.gif)

[Watch Full HD Demo (MP4)](images/demo.mp4)

## Commands

| Command | Purpose |
| --- | --- |
| **Lettering Lightbox** | Backlit signage housing with custom lettering that is made smaller when it is wider than the faceplate, font picker, rear cable notch, and separate diffuser faceplate |
| **Shape Lightbox** | Parametric hexagon, octagon, round, or rounded-square lightbox shell + faceplate |
| **Sketch Lightbox** | Turns any selected closed sketch profile into a two-part printable lightbox shell and faceplate |
| **LED Strip Clip Rail** | Snap-in mounting channel with retention lips for 5–22 mm LED strips |
| **Edit Last Lightbox** | Reopens the last Lightbox Maker dialog pre-filled with your previous parameters |
| **Replace Last Lightbox** | Takes back the last part and reopens its dialog, so the changed part takes its place |

## Light preview

The three lightbox dialogs have a **Light preview** field. Pick an LED colour and the faceplate is shown glowing in it in the 3D view. The preview changes only the look of the faceplate, not its geometry. It does not calculate brightness, hot spots or how much light the material lets through. Leave it **Off** for the standard look.

## Requirements

- SolidCraft 0.80.0 or newer


## Replace the last part

**Edit Last Lightbox** makes another part and leaves the first one in the design. **Replace Last Lightbox** takes the first one back and then opens the dialog with its values.

- It works only directly after the part was made. If you changed anything in the design since, or closed and reopened it, nothing is taken back and the command says so.
- The part is gone while the dialog is open. If you cancel, Redo in SolidCraft brings it back.

## Works well with

- [SVG Vector Importer](https://workshop.solidcraft.io/plugin/hainlein/svg-import)
- [Enclosures](https://workshop.solidcraft.io/plugin/hainlein/enclosures)
- [FDM Toolkit](https://workshop.solidcraft.io/plugin/hainlein/fdm-toolkit)

## License

Dual-licensed under MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).
