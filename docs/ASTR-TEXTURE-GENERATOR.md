# ASTR procedural texture generator

The texture generator owns the visible envelope from the rendered surface (or gas-giant cloud-top level) to the upper static atmospheric shell.

## Render contract

- All surface albedo textures are generated at runtime from deterministic body seeds. No pre-baked planet image files are loaded.
- Rocky, oceanic and icy bodies use a displaced spherical mesh plus a generated color map. The displacement is visual relief only; it is not a physical crust/mantle model.
- Gas giants use procedural banded cloud-top coloration on a spherical atmospheric envelope. They do not receive a fictitious solid ground mesh.
- Ice giants use their own blue/cyan atmospheric palette and band scale.
- The optional static atmosphere shell uses a view-angle/Fresnel scattering shader. Dynamic clouds, storms, aurorae and weather are explicitly outside this module and belong to the future dynamic-atmosphere module.
- The module has no imports, fields or callbacks for core, mantle, crust, internal heat or subsurface oceans. Subsurface layers are not rendered or queried.

## Supported families

| Family | Visible surface model |
| --- | --- |
| Rocky | Procedural mineral albedo + low-amplitude 3D relief |
| Oceanic | Procedural ocean/land mask + relief |
| Icy | Procedural ice albedo + cratered/ridged relief |
| Gas giant | Procedural latitude bands and turbulent cloud-top variation |
| Ice giant | Procedural blue/cyan bands and atmospheric variation |

The body classifier uses known Solar-System classes first and falls back to bulk density/mass for unknown bodies. Future PSFE exports should pass an explicit surface-family/material profile so the renderer can use generated composition and atmosphere data instead of name-based defaults.

## Camera / detail target

The main scene clamps a focused body's camera distance to at least 32.5 km above its mean radius. The geometry and texture budgets are chosen for the Tracking Station-style view: a close orbital inspection, not a walkable terrain scene. There is no surface collider, landing system or first-person terrain camera in this module.

## Future extension points

1. Add PSFE-authored biome, mineral, ice, ocean and cloud-top composition fields to the texture input.
2. Add deterministic multi-scale crater, ridge, dune, tectonic and flow-field generators.
3. Add LOD tiles / cube-sphere patches for close orbital detail without increasing every body's permanent mesh cost.
4. Keep time-varying clouds, storms, aurorae and atmospheric circulation in a separate dynamic-atmosphere renderer.
